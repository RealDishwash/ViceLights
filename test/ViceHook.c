// A stand-in for ViceHook.dll: runs the plugin's script on a plain thread and plays one minute of a made-up game in
// about 12 seconds: glow, then 3 stars, low health, dead, paused.
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#define API __declspec(dllexport)
static uint64_t id, out[16];
static DWORD t0;
static void (*script)(), (*unload)();
static HMODULE plugin;
static HANDLE thread;
static volatile LONG stop, calls;
static int now(void) { return (int)(GetTickCount() - t0); }
static DWORD WINAPI run(void* p) { (void)p; script(); return 0; }
API void logLine(const char* s) { printf("%5d %s\n", now(), s); fflush(stdout); }
API void scriptRegister(HMODULE m, void (*f)()) { plugin = m; script = f; }
API void scriptUnregister(HMODULE m) { (void)m; logLine("(unregistered)"); }
API void unloadHandlerRegister(HMODULE m, void (*f)()) { (void)m; unload = f; }
API void scriptWait(DWORD ms) { do { if (stop) ExitThread(0); Sleep(ms ? ms : 16); } while (now() > 10000 && !stop); }
API BOOL nativeExists(uint64_t i) { return i != 0; }
API void nativeInit(uint64_t i) { id = i; }
API void nativePush64(uint64_t c) { (void)c; }
API uint64_t* nativeCall(void) {
    int t = now();
    out[0] = out[1] = 0;
    calls++;
    switch (id) {
    case 0x6471F11FF69D8A77ull: if (t > 1000) out[0] = 7, out[1] = 9; break;
    case 0xF6740262543ACD06ull: out[0] = t > 3000 && t < 8000 ? 3 : 0; break;
    case 0x18AFB44582A4E077ull: out[0] = t > 7000 && t < 9000; break;
    case 0x158C3F087DC97878ull: out[0] = t > 5000 ? 110 : 200; break;
    case 0x17CDB10CB8FF5BE9ull: out[0] = 200; break;
    case 0x3D4E6E6637D30DF7ull: out[0] = 19; break;
    case 0x47DC2440B1E9DDCEull: out[0] = 30; break;
    }
    return out;
}
API int play(const char* path) {
    t0 = GetTickCount();
    HMODULE m = LoadLibraryA(path);
    if (!m) { printf("load failed: %lu\n", GetLastError()); return 1; }
    thread = CreateThread(0, 0, run, 0, 0, 0);
    Sleep(12000);
    if (unload) unload();
    stop = 1;
    WaitForSingleObject(thread, 3000);
    FreeLibrary(m);
    for (int i = 0; i < 50 && GetModuleHandleA(path); i++) Sleep(100);
    printf("natives called %ld times, plugin %s\n", calls, GetModuleHandleA(path) ? "STILL LOADED" : "unloaded cleanly");
    return calls < 100 || GetModuleHandleA(path) != 0;
}
