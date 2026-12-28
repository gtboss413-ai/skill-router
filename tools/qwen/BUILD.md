# Building the offline Qwen edition

End users only need the extracted platform archive. These instructions are for packagers. Build on a trusted machine in a clean checkout. Do not seed a package with a personal skill catalog.

1. Obtain [Qwen3-Embedding-0.6B](https://huggingface.co/Qwen/Qwen3-Embedding-0.6B) in the [Ollama Q8_0 variant](https://ollama.com/library/qwen3-embedding:0.6b). Use the GGUF model layer with SHA-256 `06507c7b42688469c4e7298b0a1e16deff06caf291cf0a5b278c308249c3e439`. The installer checks that exact digest.
2. Extract [llama-cpp-python 0.3.38](https://pypi.org/project/llama-cpp-python/0.3.38/#files) source archive with SHA-256 `0570c9736b5e2a239b651da18687238eeba7fc2369dcdfd8cbb009dc1321e23f`. Only the vendored llama.cpp C++ sources are required. The engine uses the batch API of this pinned revision.
3. Use Rust 1.89+, a C++17 compiler, CMake, Ninja and Python 3 on the build machine. Example for a native macOS build from the repository root, with absolute paths for the source and model.

```sh
set -eu
cmake -G Ninja -S tools/qwen -B target/engine -DLLAMA_SOURCE=/path/to/vendor/llama.cpp -DCMAKE_BUILD_TYPE=Release
cmake --build target/engine --target qwen-embed
export QWEN_WORKER="$PWD/target/engine/qwen-embed"
mkdir -p target/release
cp /path/to/qwen.gguf target/release/qwen.gguf
: > assets/qwen.seed
cargo build --release --locked --features qwen
python3 tools/qwen/seed.py target/release/skill-router
cargo build --release --locked --features qwen
cargo test --release --locked --features qwen
```

The first build creates an isolated starter index. The second embeds only the public document keys and vectors. Repeat from an empty seed whenever the model or documents change. For Windows, cross-build the worker for the matching CPU with Zig 0.14.1 targeting Windows GNU and Rust targeting `x86_64-pc-windows-gnullvm` or `aarch64-pc-windows-gnullvm`. Set `QWEN_WORKER` to the absolute path of the Windows worker executable before the final Cargo build. Use the same public seed. Check native dependencies and test the finished package on each platform.

Ship the platform router and the unchanged model file as siblings under `bin/`, together with the setup script, READMEs, sources and third-party notices. The installer creates a private worker under the selected agent's home. To revert, uninstall from the original archive before installing the other edition.
