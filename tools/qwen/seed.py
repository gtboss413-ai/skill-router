"""仅构建时，从空白 Codex 目录提取公开示例和意图向量。"""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as temp:
    home = Path(temp)
    work = home / "work"
    work.mkdir()
    env = {"HOME": temp, "USERPROFILE": temp, "CODEX_HOME": str(home / ".codex")}
    subprocess.run([binary, "--install"], env=env, cwd=work, check=True)
    report = json.loads(subprocess.check_output([binary, "--warm"], env=env, cwd=work))
    if report["skills"] != 1 or not report["complete"]:
        raise ValueError("expected a complete starter-only cache")
    pack, = (home / ".codex/skill-router/cache").glob("*/vectors-v1.pack")
    # 跳过本机目录校验和与维度，只保存文档键和向量。
    rows = pack.read_bytes()[20:]
    if len(rows) != report["summary"]["total"] * (16 + 1024 * 4):
        raise ValueError("unexpected cache layout")
    Path("assets/qwen.seed").write_bytes(rows)
