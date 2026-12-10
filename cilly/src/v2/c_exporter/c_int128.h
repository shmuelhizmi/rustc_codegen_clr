/* 128-bit integers for the generated C.

   The exporter names the two types `rcl_u128` and `rcl_i128` and writes every operation on them as one of the
   `RCL_*` macros below, never as a C operator. A compiler with `__int128` (gcc, clang) gets the macros as the
   plain expressions; any other compiler (tcc) gets a two-word struct and the functions under it.

   `RCL_EMULATE_INT128` forces the struct on a compiler that has `__int128`, which is how the emulation is checked
   against the real thing. */
#ifndef RCL_INT128_H
#define RCL_INT128_H
#include <stdint.h>
#include <math.h>

#if defined(__SIZEOF_INT128__) && !defined(__LCC__) && !defined(RCL_EMULATE_INT128)
#define RCL_NATIVE_INT128 1
typedef unsigned __int128 rcl_u128;
typedef __int128 rcl_i128;

/* A constant from its high and low 64 bits. */
#define RCL_U128_C(hi, lo) ((rcl_u128)(lo) | ((rcl_u128)(hi) << 64))
#define RCL_I128_C(hi, lo) ((rcl_i128)RCL_U128_C(hi, lo))
/* The low and high 64 bits. */
#define RCL_128_LO64(a) ((uint64_t)(a))
#define RCL_128_HI64(a) ((uint64_t)((rcl_u128)(a) >> 64))
/* The same bits as the other signedness. */
#define RCL_128_AS_U(a) ((rcl_u128)(a))
#define RCL_128_AS_I(a) ((rcl_i128)(a))
/* From a 64-bit value: `_U64` fills the high half with zeros, `_I64` with the sign. */
#define RCL_U128_FROM_U64(v) ((rcl_u128)(uint64_t)(v))
#define RCL_U128_FROM_I64(v) ((rcl_u128)(int64_t)(v))
#define RCL_I128_FROM_U64(v) ((rcl_i128)(uint64_t)(v))
#define RCL_I128_FROM_I64(v) ((rcl_i128)(int64_t)(v))

/* Signed add, subtract, multiply, shift left and negate go through the unsigned type: they wrap. */
#define RCL_U128_ADD(a, b) ((a) + (b))
#define RCL_I128_ADD(a, b) ((rcl_i128)((rcl_u128)(a) + (rcl_u128)(b)))
#define RCL_U128_SUB(a, b) ((a) - (b))
#define RCL_I128_SUB(a, b) ((rcl_i128)((rcl_u128)(a) - (rcl_u128)(b)))
#define RCL_U128_MUL(a, b) ((a) * (b))
#define RCL_I128_MUL(a, b) ((rcl_i128)((rcl_u128)(a) * (rcl_u128)(b)))
#define RCL_U128_DIV(a, b) ((a) / (b))
#define RCL_I128_DIV(a, b) ((a) / (b))
#define RCL_U128_REM(a, b) ((a) % (b))
#define RCL_I128_REM(a, b) ((a) % (b))
#define RCL_U128_AND(a, b) ((a) & (b))
#define RCL_I128_AND(a, b) ((a) & (b))
#define RCL_U128_OR(a, b) ((a) | (b))
#define RCL_I128_OR(a, b) ((a) | (b))
#define RCL_U128_XOR(a, b) ((a) ^ (b))
#define RCL_I128_XOR(a, b) ((a) ^ (b))
#define RCL_U128_SHL(a, n) ((a) << (n))
#define RCL_I128_SHL(a, n) ((rcl_i128)((rcl_u128)(a) << (n)))
#define RCL_U128_SHR(a, n) ((a) >> (n))
#define RCL_I128_SHR(a, n) ((a) >> (n))
#define RCL_U128_EQ(a, b) ((a) == (b))
#define RCL_I128_EQ(a, b) ((a) == (b))
#define RCL_U128_LT(a, b) ((a) < (b))
#define RCL_I128_LT(a, b) ((a) < (b))
#define RCL_U128_GT(a, b) ((a) > (b))
#define RCL_I128_GT(a, b) ((a) > (b))
#define RCL_U128_NOT(a) (~(a))
#define RCL_I128_NOT(a) (~(a))
#define RCL_U128_NEG(a) (-(a))
#define RCL_I128_NEG(a) ((rcl_i128)(0 - (rcl_u128)(a)))
#define RCL_U128_TO_F32(a) ((float)(a))
#define RCL_I128_TO_F32(a) ((float)(a))
#define RCL_U128_TO_F64(a) ((double)(a))
#define RCL_I128_TO_F64(a) ((double)(a))
#define RCL_U128_FROM_F64(v) ((rcl_u128)(v))
#define RCL_I128_FROM_F64(v) ((rcl_i128)(v))

#else /* no __int128: two 64-bit words, the low one first, as the value lies in memory */

typedef struct rcl_int128
{
    /* `_Alignas` and not `__attribute__((aligned))`: glibc defines `__attribute__` away for a compiler that is
       not gcc, so under tcc the attribute is dropped without a word. tcc knows `_Alignas` in its C99 mode too. */
#if (defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L) || defined(__TINYC__)
    _Alignas(16) uint64_t lo;
#else
    uint64_t lo;
#endif
    uint64_t hi;
} rcl_u128;
typedef rcl_u128 rcl_i128;

static inline rcl_u128 rcl128_make(uint64_t hi, uint64_t lo)
{
    rcl_u128 r;
    r.lo = lo;
    r.hi = hi;
    return r;
}
static inline rcl_u128 rcl128_from_i64(int64_t v)
{
    return rcl128_make(v < 0 ? ~(uint64_t)0 : 0, (uint64_t)v);
}
static inline rcl_u128 rcl128_add(rcl_u128 a, rcl_u128 b)
{
    rcl_u128 r;
    r.lo = a.lo + b.lo;
    r.hi = a.hi + b.hi + (r.lo < a.lo);
    return r;
}
static inline rcl_u128 rcl128_sub(rcl_u128 a, rcl_u128 b)
{
    rcl_u128 r;
    r.lo = a.lo - b.lo;
    r.hi = a.hi - b.hi - (a.lo < b.lo);
    return r;
}
static inline rcl_u128 rcl128_neg(rcl_u128 a)
{
    return rcl128_sub(rcl128_make(0, 0), a);
}
static inline rcl_u128 rcl128_not(rcl_u128 a)
{
    return rcl128_make(~a.hi, ~a.lo);
}
static inline rcl_u128 rcl128_and(rcl_u128 a, rcl_u128 b)
{
    return rcl128_make(a.hi & b.hi, a.lo & b.lo);
}
static inline rcl_u128 rcl128_or(rcl_u128 a, rcl_u128 b)
{
    return rcl128_make(a.hi | b.hi, a.lo | b.lo);
}
static inline rcl_u128 rcl128_xor(rcl_u128 a, rcl_u128 b)
{
    return rcl128_make(a.hi ^ b.hi, a.lo ^ b.lo);
}
/* The whole 128-bit product of two 64-bit values, from four 32-bit by 32-bit products. */
static inline rcl_u128 rcl128_mul64(uint64_t a, uint64_t b)
{
    uint64_t a0 = (uint32_t)a, a1 = a >> 32, b0 = (uint32_t)b, b1 = b >> 32;
    uint64_t p00 = a0 * b0, p01 = a0 * b1, p10 = a1 * b0, p11 = a1 * b1;
    uint64_t mid = (p00 >> 32) + (uint32_t)p01 + (uint32_t)p10;
    return rcl128_make(p11 + (p01 >> 32) + (p10 >> 32) + (mid >> 32), (mid << 32) | (uint32_t)p00);
}
static inline rcl_u128 rcl128_mul(rcl_u128 a, rcl_u128 b)
{
    rcl_u128 r = rcl128_mul64(a.lo, b.lo);
    r.hi += a.lo * b.hi + a.hi * b.lo;
    return r;
}
/* Shifts take the amount modulo 128. */
static inline rcl_u128 rcl128_shl(rcl_u128 a, uint32_t n)
{
    n &= 127;
    if (n == 0)
        return a;
    if (n >= 64)
        return rcl128_make(a.lo << (n - 64), 0);
    return rcl128_make((a.hi << n) | (a.lo >> (64 - n)), a.lo << n);
}
static inline rcl_u128 rcl128_shr_u(rcl_u128 a, uint32_t n)
{
    n &= 127;
    if (n == 0)
        return a;
    if (n >= 64)
        return rcl128_make(0, a.hi >> (n - 64));
    return rcl128_make(a.hi >> n, (a.lo >> n) | (a.hi << (64 - n)));
}
/* The sign fills the bits shifted in. */
static inline rcl_u128 rcl128_shr_i(rcl_u128 a, uint32_t n)
{
    uint64_t sign = (a.hi >> 63) ? ~(uint64_t)0 : 0;
    n &= 127;
    if (n == 0)
        return a;
    if (n == 64)
        return rcl128_make(sign, a.hi);
    if (n > 64)
        return rcl128_make(sign, (a.hi >> (n - 64)) | (sign << (128 - n)));
    return rcl128_make((a.hi >> n) | (sign << (64 - n)), (a.lo >> n) | (a.hi << (64 - n)));
}
static inline int rcl128_eq(rcl_u128 a, rcl_u128 b)
{
    return a.lo == b.lo && a.hi == b.hi;
}
static inline int rcl128_lt_u(rcl_u128 a, rcl_u128 b)
{
    return a.hi < b.hi || (a.hi == b.hi && a.lo < b.lo);
}
static inline int rcl128_lt_i(rcl_u128 a, rcl_u128 b)
{
    return (int64_t)a.hi < (int64_t)b.hi || (a.hi == b.hi && a.lo < b.lo);
}
/* Unsigned division, one bit of the quotient a round. A zero divisor divides by zero, as the hardware would. */
static inline rcl_u128 rcl128_divmod_u(rcl_u128 n, rcl_u128 d, rcl_u128 *rem)
{
    rcl_u128 q = rcl128_make(0, 0), r = rcl128_make(0, 0);
    int i;
    if (n.hi == 0 && d.hi == 0)
    {
        *rem = rcl128_make(0, n.lo % d.lo);
        return rcl128_make(0, n.lo / d.lo);
    }
    for (i = 127; i >= 0; i--)
    {
        /* `r` is below `d`, but twice `r` may not fit in 128 bits: the bit shifted out says so. */
        uint64_t carry = r.hi >> 63;
        uint64_t bit = i >= 64 ? (n.hi >> (i - 64)) & 1 : (n.lo >> i) & 1;
        r = rcl128_make((r.hi << 1) | (r.lo >> 63), (r.lo << 1) | bit);
        if (carry || !rcl128_lt_u(r, d))
        {
            r = rcl128_sub(r, d);
            if (i >= 64)
                q.hi |= (uint64_t)1 << (i - 64);
            else
                q.lo |= (uint64_t)1 << i;
        }
    }
    *rem = r;
    return q;
}
static inline rcl_u128 rcl128_div_u(rcl_u128 a, rcl_u128 b)
{
    rcl_u128 rem;
    return rcl128_divmod_u(a, b, &rem);
}
static inline rcl_u128 rcl128_rem_u(rcl_u128 a, rcl_u128 b)
{
    rcl_u128 rem;
    (void)rcl128_divmod_u(a, b, &rem);
    return rem;
}
/* Signed division rounds toward zero; the remainder has the dividend's sign. */
static inline rcl_u128 rcl128_div_i(rcl_u128 a, rcl_u128 b)
{
    int a_neg = (int)(a.hi >> 63), b_neg = (int)(b.hi >> 63);
    rcl_u128 q = rcl128_div_u(a_neg ? rcl128_neg(a) : a, b_neg ? rcl128_neg(b) : b);
    return a_neg != b_neg ? rcl128_neg(q) : q;
}
static inline rcl_u128 rcl128_rem_i(rcl_u128 a, rcl_u128 b)
{
    int a_neg = (int)(a.hi >> 63), b_neg = (int)(b.hi >> 63);
    rcl_u128 r = rcl128_rem_u(a_neg ? rcl128_neg(a) : a, b_neg ? rcl128_neg(b) : b);
    return a_neg ? rcl128_neg(r) : r;
}
/* The count of zero bits above the highest set bit of a 64-bit word, with no compiler builtin. */
static inline int rcl128_clz64(uint64_t v)
{
    int n = 0;
    if (v == 0)
        return 64;
    while (!(v >> 63))
    {
        v <<= 1;
        n++;
    }
    return n;
}
/* The top 64 significant bits of a value whose high word is not zero, and how far they were shifted down. Any
   bit lost in the shift is kept in the lowest bit, so one conversion of the result rounds as the whole would. */
static inline uint64_t rcl128_top64(rcl_u128 a, int *shift)
{
    int bits = 64 - rcl128_clz64(a.hi);
    uint64_t top = bits == 64 ? a.hi : (a.hi << (64 - bits)) | (a.lo >> bits);
    uint64_t lost = bits == 64 ? a.lo : a.lo << (64 - bits);
    *shift = bits;
    return lost ? top | 1 : top;
}
static inline double rcl128_u_to_f64(rcl_u128 a)
{
    int shift;
    uint64_t top;
    if (a.hi == 0)
        return (double)a.lo;
    top = rcl128_top64(a, &shift);
    return ldexp((double)top, shift);
}
static inline float rcl128_u_to_f32(rcl_u128 a)
{
    int shift;
    uint64_t top;
    if (a.hi == 0)
        return (float)a.lo;
    top = rcl128_top64(a, &shift);
    return ldexpf((float)top, shift);
}
static inline double rcl128_i_to_f64(rcl_u128 a)
{
    return (a.hi >> 63) ? -rcl128_u_to_f64(rcl128_neg(a)) : rcl128_u_to_f64(a);
}
static inline float rcl128_i_to_f32(rcl_u128 a)
{
    return (a.hi >> 63) ? -rcl128_u_to_f32(rcl128_neg(a)) : rcl128_u_to_f32(a);
}
/* A float's whole part; nothing for a negative value or a NaN, all ones for one too large. */
static inline rcl_u128 rcl128_u_from_f64(double v)
{
    uint64_t hi;
    if (!(v >= 1.0))
        return rcl128_make(0, 0);
    if (v >= 340282366920938463463374607431768211456.0)
        return rcl128_make(~(uint64_t)0, ~(uint64_t)0);
    if (v < 18446744073709551616.0)
        return rcl128_make(0, (uint64_t)v);
    hi = (uint64_t)(v / 18446744073709551616.0);
    return rcl128_make(hi, (uint64_t)(v - (double)hi * 18446744073709551616.0));
}
/* The signed one stops at the smallest and the largest signed value. */
static inline rcl_u128 rcl128_i_from_f64(double v)
{
    if (v >= 170141183460469231731687303715884105728.0)
        return rcl128_make(0x7fffffffffffffffuLL, ~(uint64_t)0);
    if (v <= -170141183460469231731687303715884105728.0)
        return rcl128_make(0x8000000000000000uLL, 0);
    return v < 0.0 ? rcl128_neg(rcl128_u_from_f64(-v)) : rcl128_u_from_f64(v);
}

#define RCL_U128_C(hi, lo) rcl128_make((uint64_t)(hi), (uint64_t)(lo))
#define RCL_I128_C(hi, lo) rcl128_make((uint64_t)(hi), (uint64_t)(lo))
#define RCL_128_LO64(a) ((a).lo)
#define RCL_128_HI64(a) ((a).hi)
#define RCL_128_AS_U(a) (a)
#define RCL_128_AS_I(a) (a)
#define RCL_U128_FROM_U64(v) rcl128_make(0, (uint64_t)(v))
#define RCL_U128_FROM_I64(v) rcl128_from_i64((int64_t)(v))
#define RCL_I128_FROM_U64(v) rcl128_make(0, (uint64_t)(v))
#define RCL_I128_FROM_I64(v) rcl128_from_i64((int64_t)(v))
#define RCL_U128_ADD(a, b) rcl128_add(a, b)
#define RCL_I128_ADD(a, b) rcl128_add(a, b)
#define RCL_U128_SUB(a, b) rcl128_sub(a, b)
#define RCL_I128_SUB(a, b) rcl128_sub(a, b)
#define RCL_U128_MUL(a, b) rcl128_mul(a, b)
#define RCL_I128_MUL(a, b) rcl128_mul(a, b)
#define RCL_U128_DIV(a, b) rcl128_div_u(a, b)
#define RCL_I128_DIV(a, b) rcl128_div_i(a, b)
#define RCL_U128_REM(a, b) rcl128_rem_u(a, b)
#define RCL_I128_REM(a, b) rcl128_rem_i(a, b)
#define RCL_U128_AND(a, b) rcl128_and(a, b)
#define RCL_I128_AND(a, b) rcl128_and(a, b)
#define RCL_U128_OR(a, b) rcl128_or(a, b)
#define RCL_I128_OR(a, b) rcl128_or(a, b)
#define RCL_U128_XOR(a, b) rcl128_xor(a, b)
#define RCL_I128_XOR(a, b) rcl128_xor(a, b)
#define RCL_U128_SHL(a, n) rcl128_shl(a, (uint32_t)(n))
#define RCL_I128_SHL(a, n) rcl128_shl(a, (uint32_t)(n))
#define RCL_U128_SHR(a, n) rcl128_shr_u(a, (uint32_t)(n))
#define RCL_I128_SHR(a, n) rcl128_shr_i(a, (uint32_t)(n))
#define RCL_U128_EQ(a, b) rcl128_eq(a, b)
#define RCL_I128_EQ(a, b) rcl128_eq(a, b)
#define RCL_U128_LT(a, b) rcl128_lt_u(a, b)
#define RCL_I128_LT(a, b) rcl128_lt_i(a, b)
#define RCL_U128_GT(a, b) rcl128_lt_u(b, a)
#define RCL_I128_GT(a, b) rcl128_lt_i(b, a)
#define RCL_U128_NOT(a) rcl128_not(a)
#define RCL_I128_NOT(a) rcl128_not(a)
#define RCL_U128_NEG(a) rcl128_neg(a)
#define RCL_I128_NEG(a) rcl128_neg(a)
#define RCL_U128_TO_F32(a) rcl128_u_to_f32(a)
#define RCL_I128_TO_F32(a) rcl128_i_to_f32(a)
#define RCL_U128_TO_F64(a) rcl128_u_to_f64(a)
#define RCL_I128_TO_F64(a) rcl128_i_to_f64(a)
#define RCL_U128_FROM_F64(v) rcl128_u_from_f64((double)(v))
#define RCL_I128_FROM_F64(v) rcl128_i_from_f64((double)(v))
#endif
#endif
