// 只读同目录固定模型。标准输入是连续的小端长度和 UTF-8 字节，不接收网络请求。
#include "llama.h"
#include <algorithm>
#include <atomic>
#include <functional>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

constexpr int width = 1024;
constexpr int capacity = 2048;
constexpr int parallel = 16;

#include "session.h"

static bool output(llama_context *ctx, llama_batch &batch, int count, float *single = nullptr) {
    if (!count) return true;
    llama_memory_clear(llama_get_memory(ctx), false);
    if (llama_decode(ctx, batch) != 0) return false;
    for (int seq = 0; seq < count; ++seq) {
        const float *row = llama_get_embeddings_seq(ctx, seq);
        if (!row) return false;
        double norm = 0;
        for (int col = 0; col < width; ++col) norm += double(row[col]) * row[col];
        norm = std::sqrt(norm);
        if (!std::isfinite(norm) || norm <= 0) return false;
        float result[width];
        for (int col = 0; col < width; ++col) result[col] = float(row[col] / norm);
        if (single) std::copy_n(result, width, single);
        else if (std::fwrite(result, sizeof(float), width, stdout) != width) return false;
    }
    batch.n_tokens = 0;
    return true;
}

static bool append(llama_context *ctx, const llama_vocab *vocab, llama_batch &batch, int &count, std::string &text) {
    std::vector<llama_token> tokens(capacity);
    int total = llama_tokenize(vocab, text.data(), int(text.size()), tokens.data(), capacity, true, false);
    if (total <= 0) return false;
    if (count == parallel || batch.n_tokens + total > capacity) {
        if (!output(ctx, batch, count)) return false;
        count = 0;
    }
    // 每段文本独立编号，位置从零开始，避免上下文串入下一条。
    for (int pos = 0; pos < total; ++pos) {
        int idx = batch.n_tokens++;
        batch.token[idx] = tokens[pos];
        batch.pos[idx] = pos;
        batch.n_seq_id[idx] = 1;
        batch.seq_id[idx][0] = count;
        batch.logits[idx] = 1;
    }
    return true;
}

static bool encode(llama_context *ctx, const llama_vocab *vocab, llama_batch &batch) {
    int count = 0;
    for (;;) {
        uint32_t length;
        auto size = std::fread(&length, 1, sizeof(length), stdin);
        if (size == 0 && std::feof(stdin)) break;
        if (size != sizeof(length) || !length || length > 8192) return false;
        std::string text(length, '\0');
        if (std::fread(text.data(), 1, length, stdin) != length) return false;
        if (!append(ctx, vocab, batch, count, text)) return false;
        ++count;
    }
    return output(ctx, batch, count) && std::fflush(stdout) == 0;
}

static bool single_query(llama_context *ctx, const llama_vocab *vocab, llama_batch &batch,
                        std::string &text, float *response) {
    int count = 0;
    batch.n_tokens = 0;
    return append(ctx, vocab, batch, count, text) && output(ctx, batch, 1, response);
}

// 单一上下文串行服务。看门狗还限制半开连接和阻塞写入的最长存活时间。
static std::atomic<long long> active;
static long long seconds_now() {
    return std::chrono::duration_cast<std::chrono::seconds>(session::Clock::now().time_since_epoch()).count();
}

static void serve(session::Handle listener, llama_context *ctx, const llama_vocab *vocab, llama_batch &batch) {
    using namespace session;
    active = seconds_now();
    std::thread([] {
        for (;;) {
            std::this_thread::sleep_for(std::chrono::seconds(1));
            if (seconds_now() - active.load() >= idle.count()) {
#ifndef _WIN32
                unlink(endpoint.sun_path);
#endif
                std::_Exit(0);
            }
        }
    }).detach();
    for (;;) {
        auto channel = accept_local(listener);
        if (channel == invalid) break;
        uint32_t size = 0;
        bool stop = false;
        if (peer(channel, true) && transfer(channel, &size, sizeof(size), false) && size <= limit) {
            active = seconds_now();
            std::string text(size, '\0');
            float result[width]{};
            stop = !size;
            if (stop || (transfer(channel, text.data(), size, false)
                    && single_query(ctx, vocab, batch, text, result))) {
                transfer(channel, result, stop ? 1 : sizeof(result), true);
            }
        }
        finish(channel, true);
        if (stop) break;
    }
#ifndef _WIN32
    unlink(endpoint.sun_path);
#endif
}

int main(int argc, char **argv) {
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
#endif
    std::string mode = argc == 2 ? argv[1] : "";
    std::string text;
    float response[width]{};
    auto listener = session::invalid;
    if (mode == "--serve") {
        if (!session::init() || (listener = session::listen_local()) == session::invalid) return 1;
    } else if (mode == "--stop") {
        return !session::init() || session::request(text, response) ? 0 : 1;
    } else if (mode == "--reuse") {
        uint32_t size;
        if (std::fread(&size, sizeof(size), 1, stdin) != 1 || !size || size > session::limit) return 1;
        text.resize(size);
        if (std::fread(text.data(), 1, size, stdin) != size || std::getchar() != EOF) return 1;
        if (session::init() && session::request(text, response))
            return std::fwrite(response, sizeof(response), 1, stdout) == 1 ? 0 : 1;
    } else if (argc != 1) return 1;
    llama_log_set([](ggml_log_level, const char *, void *) {}, nullptr);
    llama_backend_init();
    auto options = llama_model_default_params();
    options.n_gpu_layers = 0;
    auto model = llama_model_load_from_file("qwen.gguf", options);
    if (!model || llama_model_n_embd_out(model) != width) return 2;
    auto params = llama_context_default_params();
    params.embeddings = true;
    params.pooling_type = LLAMA_POOLING_TYPE_LAST;
    params.n_ctx = params.n_batch = params.n_ubatch = capacity;
    params.n_seq_max = mode.empty() ? parallel : 1;
    params.kv_unified = true;
    params.n_threads = params.n_threads_batch = 4;
    auto ctx = llama_init_from_model(model, params);
    if (!ctx) return 3;
    auto batch = llama_batch_init(capacity, 0, 1);
    auto vocab = llama_model_get_vocab(model);
    bool ok = true;
    if (mode == "--serve") serve(listener, ctx, vocab, batch);
    else if (mode == "--reuse")
        ok = single_query(ctx, vocab, batch, text, response) && std::fwrite(response, sizeof(response), 1, stdout) == 1;
    else ok = encode(ctx, vocab, batch);
    llama_batch_free(batch);
    llama_free(ctx);
    llama_model_free(model);
    llama_backend_free();
    return ok ? 0 : 4;
}
