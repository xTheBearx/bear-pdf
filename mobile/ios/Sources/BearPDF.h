// Rust owns the returned string until the caller passes it to bear_free.
#pragma once
#if defined(__APPLE__)
#include <os/proc.h>
#endif

char *bear_dispatch(const char *request, const char *path);
void bear_free(char *response);
