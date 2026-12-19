// The crash guard: runs `body(context)` under structured exception handling, so that an access
// violation or another fault in a plugin's code comes back as its exception code instead of
// ending the process. 0 when the body returned normally.
#include <windows.h>

typedef void (*jam_body)(void *context);

unsigned long jam_guarded(jam_body body, void *context) {
    __try {
        body(context);
        return 0;
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        unsigned long code = GetExceptionCode();
        return code == 0 ? 1 : code;
    }
}
