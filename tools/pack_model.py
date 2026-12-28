"""开发者在打包时运行。固定上游文件摘要，生成供 Rust 嵌入的只读模型。"""
import hashlib
import json
import sys
from pathlib import Path

import numpy as np

source = Path(sys.argv[1])


def checked(name, digest):
    data = (source / name).read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"unexpected model file: {name}")
    return data


tokens = checked("tokenizer.json", "19f1909063da3cfe3bd83a782381f040dccea475f4816de11116444a73e1b6a1")
weights = checked("model.safetensors", "14b5eb39cb4ce5666da8ad1f3dc6be4346e9b2d601c073302fa0a31bf7943397")
vocab = json.loads(tokens)["model"]["vocab"]
rows = np.frombuffer(weights, dtype="<f4", offset=8 + int.from_bytes(weights[:8], "little"))
rows = rows.reshape(len(vocab), 256)
# PAD 和 UNK 不参与平均。词表按字节排序，运行时可直接二分，无需反序列化。
order = sorted(range(2, len(vocab)), key=lambda index: vocab[index][0])
pieces = [vocab[index][0].encode() for index in order]
offsets = np.cumsum([0] + list(map(len, pieces)), dtype="<u4")
scores = np.array([vocab[index][1] for index in order], dtype="<f4")
target = Path("assets/potion.bin")
temporary = target.with_suffix(".bin.tmp")
with temporary.open("wb") as output:
    offsets.tofile(output)
    scores.tofile(output)
    output.write(b"".join(pieces))
    # 每个词独立缩放，两个有符号权重共用一个字节。
    for start in range(0, len(order), 4096):
        block = rows[order[start:start + 4096]]
        scales = np.maximum(np.abs(block).max(axis=1) / 7, 1e-12)
        packed = (np.rint(block / scales[:, None]) + 8).astype("u1")
        np.hstack([scales.astype("<f4").view("u1").reshape(-1, 4),
                   packed[:, ::2] | (packed[:, 1::2] << 4)]).tofile(output)

if hashlib.sha256(temporary.read_bytes()).hexdigest() != "2b825cb613fe92a9f540a3baf8f466d20af71c8e6608ba548da61083d4eeb508":
    raise ValueError("unexpected quantization output")
temporary.replace(target)
