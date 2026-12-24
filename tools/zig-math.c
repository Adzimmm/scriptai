// Names LLVM asks for that Zig's Windows library does not have.
double sin(double), cos(double);
float sinf(float), cosf(float);
void sincos(double x, double *s, double *c) { *s = sin(x); *c = cos(x); }
void sincosf(float x, float *s, float *c) { *s = sinf(x); *c = cosf(x); }
long double truncl(long double x) {
    return x > -9e18L && x < 9e18L ? (long double)(long long)x : x;
}
long double roundl(long double x) { return truncl(x < 0 ? x - 0.5L : x + 0.5L); }
