/* Prints the result of every `RCL_*` 128-bit operation over edge values and random values.
   The same source is built with native `__int128`, with the emulation forced, and with tcc; the three outputs
   must be the same text. Inputs whose native result is undefined in C are left out. */
#include <stdio.h>
#include <string.h>
#include "c_int128.h"

static uint64_t state = 0x9E3779B97F4A7C15uLL;
static uint64_t next(void)
{
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    return state;
}
static void show(const char *what, rcl_u128 v)
{
    printf("%s %016llx%016llx\n", what, (unsigned long long)RCL_128_HI64(v), (unsigned long long)RCL_128_LO64(v));
}
static void show_int(const char *what, int v)
{
    printf("%s %d\n", what, v);
}
static void show_f64(const char *what, double v)
{
    uint64_t bits;
    memcpy(&bits, &v, 8);
    printf("%s %016llx\n", what, (unsigned long long)bits);
}
static void show_f32(const char *what, float v)
{
    uint32_t bits;
    memcpy(&bits, &v, 4);
    printf("%s %08x\n", what, bits);
}
static int is_zero(rcl_u128 v)
{
    return RCL_128_HI64(v) == 0 && RCL_128_LO64(v) == 0;
}
static int is_min(rcl_u128 v)
{
    return RCL_128_HI64(v) == 0x8000000000000000uLL && RCL_128_LO64(v) == 0;
}
static int is_minus_one(rcl_u128 v)
{
    return RCL_128_HI64(v) == ~(uint64_t)0 && RCL_128_LO64(v) == ~(uint64_t)0;
}
static void one(rcl_u128 a)
{
    rcl_i128 s = RCL_128_AS_I(a);
    uint32_t n;
    show("a", a);
    show("not_u", RCL_U128_NOT(a));
    show("not_i", RCL_128_AS_U(RCL_I128_NOT(s)));
    show("neg_u", RCL_U128_NEG(a));
    show("neg_i", RCL_128_AS_U(RCL_I128_NEG(s)));
    show_f64("u_f64", RCL_U128_TO_F64(a));
    show_f64("i_f64", RCL_I128_TO_F64(s));
    show_f32("u_f32", RCL_U128_TO_F32(a));
    show_f32("i_f32", RCL_I128_TO_F32(s));
    for (n = 0; n < 128; n++)
    {
        printf("%u ", n);
        show("shl_u", RCL_U128_SHL(a, n));
        show("shl_i", RCL_128_AS_U(RCL_I128_SHL(s, n)));
        show("shr_u", RCL_U128_SHR(a, n));
        show("shr_i", RCL_128_AS_U(RCL_I128_SHR(s, n)));
    }
}
static void two(rcl_u128 a, rcl_u128 b)
{
    rcl_i128 sa = RCL_128_AS_I(a), sb = RCL_128_AS_I(b);
    show("a", a);
    show("b", b);
    show("add_u", RCL_U128_ADD(a, b));
    show("add_i", RCL_128_AS_U(RCL_I128_ADD(sa, sb)));
    show("sub_u", RCL_U128_SUB(a, b));
    show("sub_i", RCL_128_AS_U(RCL_I128_SUB(sa, sb)));
    show("mul_u", RCL_U128_MUL(a, b));
    show("mul_i", RCL_128_AS_U(RCL_I128_MUL(sa, sb)));
    show("and_u", RCL_U128_AND(a, b));
    show("and_i", RCL_128_AS_U(RCL_I128_AND(sa, sb)));
    show("or_u", RCL_U128_OR(a, b));
    show("or_i", RCL_128_AS_U(RCL_I128_OR(sa, sb)));
    show("xor_u", RCL_U128_XOR(a, b));
    show("xor_i", RCL_128_AS_U(RCL_I128_XOR(sa, sb)));
    show_int("eq_u", RCL_U128_EQ(a, b) ? 1 : 0);
    show_int("eq_i", RCL_I128_EQ(sa, sb) ? 1 : 0);
    show_int("lt_u", RCL_U128_LT(a, b) ? 1 : 0);
    show_int("lt_i", RCL_I128_LT(sa, sb) ? 1 : 0);
    show_int("gt_u", RCL_U128_GT(a, b) ? 1 : 0);
    show_int("gt_i", RCL_I128_GT(sa, sb) ? 1 : 0);
    if (!is_zero(b))
    {
        show("div_u", RCL_U128_DIV(a, b));
        show("rem_u", RCL_U128_REM(a, b));
        if (!(is_min(a) && is_minus_one(b)))
        {
            show("div_i", RCL_128_AS_U(RCL_I128_DIV(sa, sb)));
            show("rem_i", RCL_128_AS_U(RCL_I128_REM(sa, sb)));
        }
    }
}
static void narrow(uint64_t v)
{
    printf("v %016llx\n", (unsigned long long)v);
    show("u_from_u64", RCL_U128_FROM_U64(v));
    show("u_from_i64", RCL_U128_FROM_I64((int64_t)v));
    show("i_from_u64", RCL_128_AS_U(RCL_I128_FROM_U64(v)));
    show("i_from_i64", RCL_128_AS_U(RCL_I128_FROM_I64((int64_t)v)));
    show("u_from_i32", RCL_U128_FROM_I64((int32_t)v));
    show("u_from_u8", RCL_U128_FROM_U64((uint8_t)v));
}
/* `v` is at least 0 and below 2 to the 128. The signed conversions are defined in C only below 2 to the 127
   (a random value can round up to it), and the float one only while the float stays below 2 to the 128. */
static void from_float(double v)
{
    show_f64("f", v);
    show("u_from_f64", RCL_U128_FROM_F64(v));
    if (v < 170141183460469231731687303715884105728.0)
    {
        show("i_from_f64", RCL_128_AS_U(RCL_I128_FROM_F64(v)));
        show("i_from_neg_f64", RCL_128_AS_U(RCL_I128_FROM_F64(-v)));
    }
    if ((double)(float)v < 340282366920938463463374607431768211456.0)
        show("u_from_f32", RCL_U128_FROM_F64((float)v));
}
int main(void)
{
    static const uint64_t words[] = {
        0, 1, 2, 3, 7, 10, 0xff, 0x100, 0xffff, 0x7fffffff, 0x80000000uLL, 0xffffffffuLL, 0x100000000uLL,
        0x100000001uLL, 0x7fffffffffffffffuLL, 0x8000000000000000uLL, 0x8000000000000001uLL,
        0xfffffffffffffffeuLL, 0xffffffffffffffffuLL, 0x0123456789abcdefuLL, 0xfedcba9876543210uLL,
        0x00000000ffffffffuLL << 16, 0xdeadbeefcafebabeuLL,
    };
    static const double floats[] = {
        0.0, 0.25, 0.5, 0.99, 1.0, 1.5, 2.0, 255.75, 65536.0, 4294967295.0, 4294967296.0, 9007199254740992.0,
        9223372036854775807.0, 9223372036854775808.0, 18446744073709551615.0, 18446744073709551616.0,
        18446744073709555712.0, 36893488147419103232.0, 1e20, 1e25, 1e30, 1e35, 1e38,
        85070591730234615865843651857942052864.0, 170141183460469211735141540223904743424.0,
    };
    enum { WORDS = sizeof(words) / sizeof(words[0]), FLOATS = sizeof(floats) / sizeof(floats[0]) };
    static rcl_u128 edges[WORDS * WORDS];
    int i, j, count = 0;
    printf("size %d align %d\n", (int)sizeof(rcl_u128), (int)__alignof__(rcl_u128));
    for (i = 0; i < WORDS; i++)
        for (j = 0; j < WORDS; j++)
            edges[count++] = RCL_U128_C(words[i], words[j]);
    for (i = 0; i < count; i++)
        one(edges[i]);
    for (i = 0; i < count; i++)
        for (j = 0; j < count; j += 1 + (i % 3))
            two(edges[i], edges[j]);
    for (i = 0; i < WORDS; i++)
        narrow(words[i]);
    for (i = 0; i < FLOATS; i++)
        from_float(floats[i]);
    for (i = 0; i < 20000; i++)
    {
        /* Shifting down by a random amount gives values of every size, so small divisors and short values
           come up as often as long ones. */
        /* One draw a statement: the order in which a call's arguments are worked out is not fixed. */
        uint64_t r[10];
        rcl_u128 a, b;
        int k;
        for (k = 0; k < 10; k++)
            r[k] = next();
        a = RCL_U128_SHR(RCL_U128_C(r[0], r[1]), r[2] % 128);
        b = RCL_U128_SHR(RCL_U128_C(r[3], r[4]), r[5] % 128);
        if (r[6] % 4 == 0)
            a = RCL_U128_NEG(a);
        if (r[6] % 4 == 1)
            b = RCL_U128_NEG(b);
        two(a, b);
        if (i % 50 == 0)
            one(a);
        narrow(r[7] >> (r[8] % 64));
        /* A float in range from a random value: the top bit is cleared so it is below 2 to the 127. */
        from_float(RCL_U128_TO_F64(RCL_U128_SHR(a, 1)) + (double)(r[9] % 1000) / 1000.0);
        from_float((double)RCL_U128_TO_F32(RCL_U128_SHR(a, 2)));
    }
    return 0;
}
