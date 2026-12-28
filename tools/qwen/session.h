// 仅在安装目录内复用 CPU 模型。每次连接一条查询，禁止通过命令行或文件传查询。
#pragma once
#include <chrono>
#include <cstring>
#include <thread>
#ifdef _WIN32
#include <windows.h>
#else
#include <fcntl.h>
#include <signal.h>
#include <spawn.h>
#include <sys/file.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>
#endif

namespace session {
using namespace std::chrono_literals;
using Clock = std::chrono::steady_clock;
constexpr auto idle = 60s;
constexpr uint32_t limit = 8192;
#ifdef _WIN32
using Handle = HANDLE;
const Handle invalid = INVALID_HANDLE_VALUE;
static std::wstring executable, endpoint;

static bool init() {
    wchar_t path[32768];
    auto size = GetModuleFileNameW(nullptr, path, 32768);
    if (!size || size >= 32768) return false;
    executable.assign(path, size);
    endpoint = L"\\\\.\\pipe\\skill-router-" + std::to_wstring(std::hash<std::wstring>{}(executable));
    return true;
}

// 名称仅用于定位，收发前还要验证两端均为本次安装的程序。
static bool peer(Handle pipe, bool server) {
    ULONG pid;
    if (!(server ? GetNamedPipeClientProcessId(pipe, &pid) : GetNamedPipeServerProcessId(pipe, &pid))) return false;
    auto process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!process) return false;
    wchar_t path[32768];
    DWORD size = 32768;
    bool same = QueryFullProcessImageNameW(process, 0, path, &size) && executable == path;
    CloseHandle(process);
    return same;
}

static bool launch() {
    STARTUPINFOW startup{};
    startup.cb = sizeof(startup);
    // 独立进程不能继续持有本轮的标准管道，否则父进程读不到 EOF。
    startup.dwFlags = STARTF_USESTDHANDLES;
    startup.hStdInput = startup.hStdOutput = startup.hStdError = INVALID_HANDLE_VALUE;
    PROCESS_INFORMATION info{};
    wchar_t command[] = L"qwen-embed.exe --serve";
    if (!CreateProcessW(executable.c_str(), command, nullptr, nullptr, FALSE,
            DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP, nullptr, nullptr, &startup, &info)) return false;
    CloseHandle(info.hThread);
    CloseHandle(info.hProcess);
    return true;
}

static Handle listen_local() {
    return CreateNamedPipeW(endpoint.c_str(), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
        PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS, 1, 8192, 16384, 100, nullptr);
}
static Handle accept_local(Handle pipe) {
    return ConnectNamedPipe(pipe, nullptr) || GetLastError() == ERROR_PIPE_CONNECTED ? pipe : invalid;
}
static Handle connect_local(bool &missing) {
    auto pipe = CreateFileW(endpoint.c_str(), GENERIC_READ | GENERIC_WRITE, 0, nullptr,
        OPEN_EXISTING, SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, nullptr);
    missing = pipe == invalid && GetLastError() == ERROR_FILE_NOT_FOUND;
    return pipe;
}
static void finish(Handle channel, bool server) {
    if (server) {
        FlushFileBuffers(channel);
        DisconnectNamedPipe(channel);
    } else CloseHandle(channel);
}
#else
using Handle = int;
constexpr Handle invalid = -1;
static sockaddr_un endpoint{};
static pid_t starter = -1;

static bool init() {
    signal(SIGPIPE, SIG_IGN);
    endpoint.sun_family = AF_UNIX;
    std::strcpy(endpoint.sun_path, "./.qwen.sock");
    struct stat prior{};
    if (!lstat(endpoint.sun_path, &prior) && (!S_ISSOCK(prior.st_mode) || prior.st_uid != geteuid())) return false;
    struct stat dir{};
    return stat(".", &dir) == 0 && dir.st_uid == geteuid() && !(dir.st_mode & 0022);
}
static bool peer(Handle channel, bool) {
    uid_t uid;
    gid_t gid;
    return getpeereid(channel, &uid, &gid) == 0 && uid == geteuid();
}
static bool launch() {
    posix_spawn_file_actions_t actions;
    if (posix_spawn_file_actions_init(&actions)) return false;
    char program[] = "./qwen-embed", mode[] = "--serve";
    char *args[] = {program, mode, nullptr};
    char *env[] = {nullptr};
    bool ok = !posix_spawn_file_actions_addopen(&actions, 0, "/dev/null", O_RDONLY, 0)
        && !posix_spawn_file_actions_addopen(&actions, 1, "/dev/null", O_WRONLY, 0)
        && !posix_spawn_file_actions_addopen(&actions, 2, "/dev/null", O_WRONLY, 0)
        && !posix_spawn(&starter, program, &actions, nullptr, args, env);
    posix_spawn_file_actions_destroy(&actions);
    return ok;
}
static Handle listen_local() {
    setsid();
    umask(0077);
    // 绑定前选出唯一进程。仅持锁者可以清理异常退出遗留的套接字。
    int lock = open("qwen.gguf", O_RDONLY | O_NOFOLLOW);
    if (lock < 0 || flock(lock, LOCK_EX | LOCK_NB)) return invalid;
    struct stat prior{};
    if (!lstat(endpoint.sun_path, &prior)) {
        if (!S_ISSOCK(prior.st_mode) || prior.st_uid != geteuid()) return invalid;
        unlink(endpoint.sun_path);
    }
    int channel = socket(AF_UNIX, SOCK_STREAM, 0);
    if (channel < 0 || bind(channel, reinterpret_cast<sockaddr *>(&endpoint), sizeof(endpoint))
        || listen(channel, 16)) return invalid;
    return channel;
}
static Handle accept_local(Handle listener) {
    return accept(listener, nullptr, nullptr);
}
static Handle connect_local(bool &missing) {
    int channel = socket(AF_UNIX, SOCK_STREAM, 0);
    if (channel >= 0 && !connect(channel, reinterpret_cast<sockaddr *>(&endpoint), sizeof(endpoint))) return channel;
    missing = errno == ENOENT || errno == ECONNREFUSED;
    if (channel >= 0) close(channel);
    return invalid;
}
static void finish(Handle channel, bool) { close(channel); }
#endif

static bool transfer(Handle channel, void *buffer, size_t size, bool sending) {
    auto bytes = static_cast<char *>(buffer);
    while (size) {
#ifdef _WIN32
        DWORD count;
        if (!(sending ? WriteFile(channel, bytes, DWORD(size), &count, nullptr)
                      : ReadFile(channel, bytes, DWORD(size), &count, nullptr))) return false;
#else
        auto count = sending ? write(channel, bytes, size) : read(channel, bytes, size);
#endif
        if (count <= 0) return false;
        size -= count;
        bytes += count;
    }
    return true;
}

// 本机 IPC 不可用时由调用方走原单次推理。客户端仍由 Rust 的总时限约束。
static bool request(std::string &text, float *response) {
    auto deadline = Clock::now() + 1200ms;
    bool started = false;
    do {
        bool missing = false;
        auto channel = connect_local(missing);
        if (channel != invalid) {
            uint32_t size = uint32_t(text.size());
            bool ok = peer(channel, false) && transfer(channel, &size, sizeof(size), true)
                && transfer(channel, text.data(), size, true)
                && transfer(channel, response, size ? width * sizeof(float) : 1, false);
            finish(channel, false);
            return ok;
        }
#ifndef _WIN32
        if (!missing) return text.empty();
        // 沙箱可能允许创建进程但禁止绑定套接字。启动失败后立即改用单次推理。
        if (started && waitpid(starter, nullptr, WNOHANG) > 0) break;
#endif
        if (missing && !started) {
            if (text.empty()) return true;
            if (!launch()) break;
            started = true;
        }
        std::this_thread::sleep_for(5ms);
    } while (Clock::now() < deadline);
    return false;
}
} // namespace session
