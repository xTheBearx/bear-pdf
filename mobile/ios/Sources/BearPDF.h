// Rust owns the returned string until the caller passes it to bear_free.
#pragma once
char *bear_dispatch(const char *request, const char *path);
void bear_free(char *response);
