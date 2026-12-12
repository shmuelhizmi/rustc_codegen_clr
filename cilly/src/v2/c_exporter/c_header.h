#include <stdio.h>
#include <stdint.h>
/* 128-bit integers are `rcl_u128` and `rcl_i128` from c_int128.h, which the exporter writes above this file.
   Everything here works on them through the `RCL_*` macros, so it is the same text for a compiler with
   `__int128` and for one without. */
#if !defined(__TINYC__) && !defined(__LCC__)
#include <stdbool.h>
#elif defined(__LCC__)
#define bool uint8_t
#define false 0
#define true 1
#else
#define bool _Bool
#define false 0
#define true 1
#endif
#ifdef __LCC__
#define __func__ "unknown"
#endif
#include <stdlib.h>
#include <string.h>
#ifndef __SDCC
#include <math.h>
#endif
#ifdef __LCC__
#define inline
#endif
/* The layout of a type whose alignment is known: no padding but its own, aligned to `align`. glibc defines
   `__attribute__` away for compilers it does not know, so the other spelling is used. */
/* tcc has no 16-bit float. Its values are held in a 16-bit integer, which keeps the layout of what holds them;
   arithmetic on them is not supported there. */
#ifdef __TINYC__
#define _Float16 uint16_t
#endif
#if defined(__GNUC__) || defined(__clang__) || defined(__TINYC__)
#define RCL_PACKED __attribute((packed))
#define RCL_LAYOUT(align) __attribute((packed, aligned(align)))
#else
#define RCL_PACKED
#define RCL_LAYOUT(align)
#endif
#if !(defined(__TINYC__) || defined(__SDCC) || defined(_MSC_VER))
#include <mm_malloc.h>
#elif defined(_MSC_VER)
void * _aligned_malloc(
    size_t size,
    size_t alignment
);
static inline void* _mm_malloc(size_t size, size_t align){
    return _aligned_malloc(align,size);
}
static inline void _mm_free (void *p){
    _aligned_free(p);
}
#else
static inline void* _mm_malloc(size_t size, size_t align){
    return aligned_alloc(align,size);
}
static inline void _mm_free (void *p){
    free(p);
}
#endif
#if (defined(__TINYC__) || defined(__SDCC) || defined(__LCC__))
static inline uint16_t __builtin_bswap16(uint16_t val){
    uint16_t res;
    uint8_t* ptr = (uint8_t*)&val;
    uint8_t* rptr = (uint8_t*)&res;
    rptr[0] = ptr[1];
    rptr[1] = ptr[0];
    return res;
}
static inline uint32_t __builtin_bswap32(uint32_t val){
    uint32_t res;
    uint8_t* ptr = (uint8_t*)&val;
    uint8_t* rptr = (uint8_t*)&res;
    rptr[0] = ptr[3];
    rptr[1] = ptr[2];
    rptr[2] = ptr[1];
    rptr[3] = ptr[0];
    return res;
}
static inline uint64_t __builtin_bswap64(uint64_t val){
    uint64_t res;
    uint8_t* ptr = (uint8_t*)&val;
    uint8_t* rptr = (uint8_t*)&res;
    rptr[0] = ptr[7];
    rptr[1] = ptr[6];
    rptr[2] = ptr[5];
    rptr[3] = ptr[4];
    rptr[4] = ptr[3];
    rptr[5] = ptr[2];
    rptr[6] = ptr[1];
    rptr[7] = ptr[0];
    return res;
}
#endif
/* The bytes of a 128-bit value in the opposite order: each half reversed, and the two halves swapped. */
static inline rcl_u128 rcl_bswap128(rcl_u128 val){
    return RCL_U128_C(__builtin_bswap64(RCL_128_LO64(val)), __builtin_bswap64(RCL_128_HI64(val)));
}
/* A compiler with no thread-local storage gets one copy shared by every thread, which is only right for a
   single-threaded program. tcc has real thread-local storage since 2026: the exporter probes the compiler and
   defines RCL_NATIVE_TLS when `_Thread_local` compiles. */
#if (defined(__TINYC__) && !defined(RCL_NATIVE_TLS)) || defined(__COMPCERT__) || defined(__LCC__)
#define _Thread_local __attribute__((section(".tbss")))
#elif defined(_MSC_VER)
#define _Thread_local __declspec(thread)
#elif defined(__SDCC)
// Assumes single-threaded env!
#define _Thread_local 
#endif

#if !(defined(__SDCC) || defined(_MSC_VER) || defined(__COMPCERT__) || defined(__LCC__))
#define FORCE_NOT_ZST 
#else
#define FORCE_NOT_ZST char force_not_zst;
#endif

#if !(defined(__SDCC) || defined(_MSC_VER) || defined(__LCC__))
#include <alloca.h>
#define register_alloca_aligned(type, align, hash)
#define loc_alloc_aligned(name, type, align, hash) name = (void*)((((size_t)(alloca(sizeof(type) + align) + align - 1)) / align)*align);
#elif defined(_MSC_VER)
#define alloca _alloca
#define register_alloca_aligned(type, align, hash)
#define loc_alloc_aligned(name, type, align, hash) name = (void*)((((size_t)(alloca(sizeof(type) + align) + align - 1)) / align)*align);
#else
#define register_alloca_aligned(type, align, hash) char hash[sizeof(type) + align];  
#define loc_alloc_aligned(name, type, align, hash) name = (void*)((((size_t)(&hash + align - 1)) / align)*align); 
#endif

// A value more aligned than the stack comes to a function by its address, in the parameter rcl_arg<at>. The
// function copies it to bytes aligned as the type asks, and reads and writes it there, through rcl_at<at>.
#define RCL_ARG_BY_ADDRESS(type, at, align) \
    uint8_t rcl_bytes##at[sizeof(type) + (align)]; \
    type* const rcl_at##at = (type*)(((uintptr_t)rcl_bytes##at + (align) - 1) & ~((uintptr_t)(align) - 1)); \
    memcpy((void*)rcl_at##at, rcl_arg##at, sizeof(type));

#ifdef __clang__
#define _Float128 long double
#endif

#ifdef FLT16_MIN
static inline _Float16 System_Half_op_Explicitf32f16(float val){
    return (_Float16)val;
}
#endif

/* Allocator APIs*/
#define System_Runtime_InteropServices_Marshal_AllocHGlobali32isize(size) malloc(size)
#define System_Runtime_InteropServices_Marshal_AllocHGlobalisizeisize(size) malloc(size)
#define System_Runtime_InteropServices_Marshal_ReAllocHGlobalisizeisizeisize(ptr, new_size) realloc(ptr, new_size)
#define System_Runtime_InteropServices_Marshal_FreeHGlobalisizev(ptr) free(ptr)
static void pal_internal_error(){}
#ifdef __LCC__
void* aligned_alloc(size_t align, size_t size){
	if(align > 8) abort();
	return malloc(size);
}
#endif
static inline void* System_Runtime_InteropServices_NativeMemory_AlignedAllocusizeusizepv(size_t size,size_t align) {
    if (align > (0x10000))pal_internal_error();
    return aligned_alloc(align, size);
}
#define System_Runtime_InteropServices_NativeMemory_AlignedFreepvv free
/* The LLVM intrinsics the standard library calls by name. */
static inline void rcl_llvm_x86_sse2_pause(void) { __asm__ volatile("pause"); }
/* Resizes an allocation of the Rust allocator. Every allocation comes from the C allocator, so one whose alignment
   the C allocator gives anyway is resized by it; a stricter one moves, keeping the bytes both sizes have. */
static inline void *rcl_realloc(void *ptr, size_t old_size, size_t align, size_t new_size)
{
    if (align <= 2 * sizeof(void *))
        return realloc(ptr, new_size);
    void *moved = _mm_malloc(new_size, align);
    if (moved == (void *)0)
        return moved;
    memcpy(moved, ptr, old_size < new_size ? old_size : new_size);
    _mm_free(ptr);
    return moved;
}
static inline void *System_Runtime_InteropServices_NativeMemory_AlignedReallocpvusizeuspv(void *ptr, uintptr_t size, uintptr_t align)
{
    void *new_buff = aligned_alloc(align, size);
    memcpy(new_buff, ptr, size);
    free(ptr);
    return new_buff;
}
/*Utility macros*/
#ifndef __SDCC
#define eprintf(...) fprintf(stderr, __VA_ARGS__)
#define BUILTIN_UNSUPORTED(NAME,OUTPUT, ARGLIST) static inline OUTPUT NAME ARGLIST { eprintf("Function " #NAME "is not yet supported!"); abort();}
#else
#define eprintf(...) printf(__VA_ARGS__)
#define BUILTIN_UNSUPORTED(NAME,OUTPUT, ARGLIST) static inline OUTPUT NAME ARGLIST { eprintf("Function " #NAME "is not yet supported!"); abort();}
#endif
#if defined(__SDCC) || defined(__LCC__)
#define NAN (0.0 / 0.0)
#endif
#ifdef __SDCC
void abort(){
    printf("Called abort");
    while(1);
}
#endif
/*Wrappers for certain 128 bit ops: TODO: remove this once all ops are ported to new cilly builtins*/
#define System_UInt128_op_Additionu128u128u128(lhs, rhs) RCL_U128_ADD(lhs, rhs)
#define System_Int128_op_Additioni128i128i128(lhs, rhs) RCL_I128_ADD(lhs, rhs)

#define System_UInt128_op_Subtractionu128u128u128(lhs, rhs) RCL_U128_SUB(lhs, rhs)
#define System_Int128_op_Subtractioni128i128i128(lhs, rhs) RCL_I128_SUB(lhs, rhs)

#define System_Int128_op_LessThani128i128b(lhs, rhs) RCL_I128_LT(lhs, rhs)
#define System_UInt128_op_LessThanu128u128b(lhs, rhs) RCL_U128_LT(lhs, rhs)

#define System_Int128_op_GreaterThani128i128b(lhs, rhs) RCL_I128_GT(lhs, rhs)
#define System_UInt128_op_GreaterThanu128u128b(lhs, rhs) RCL_U128_GT(lhs, rhs)

#define System_UInt128_op_Multiplyu128u128u128(lhs, rhs) RCL_U128_MUL(lhs, rhs)
#define System_Int128_op_Multiplyi128i128i128(lhs, rhs) RCL_I128_MUL(lhs, rhs)

#define System_UInt128_op_Divisionu128u128u128(lhs, rhs) RCL_U128_DIV(lhs, rhs)
#define System_UInt128_op_RightShiftu128i32u128(val, amount) RCL_U128_SHR(val, amount)
#define System_Int128_op_RightShifti128i32i128(val, amount) RCL_I128_SHR(val, amount)

#define System_Int128_op_LeftShifti128i32i128(val, amount) RCL_I128_SHL(val, amount)
#define System_UInt128_op_LeftShiftu128i32u128(val, amount) RCL_U128_SHL(val, amount)

#define System_Int128_op_BitwiseOri128i128i128(lhs, rhs) RCL_I128_OR(lhs, rhs)
#define System_UInt128_op_BitwiseOru128u128u128(lhs, rhs) RCL_U128_OR(lhs, rhs)

#define System_Int128_op_ExclusiveOri128i128i128(lhs, rhs) RCL_I128_XOR(lhs, rhs)
#define System_UInt128_op_ExclusiveOru128u128u128(lhs, rhs) RCL_U128_XOR(lhs, rhs)

#define System_Int128_op_BitwiseAndi128i128i128(lhs, rhs) RCL_I128_AND(lhs, rhs)
#define System_UInt128_op_BitwiseAndu128u128u128(lhs, rhs) RCL_U128_AND(lhs, rhs)

#define System_Int128_op_UnaryNegationi128i128(val) RCL_I128_NEG(val)

#define System_UInt128_op_Explicitu128u64(val) ((uint64_t)RCL_128_LO64(val))
#define System_UInt128_op_Explicitu128u32(val) ((uint32_t)RCL_128_LO64(val))
#define System_UInt128_op_Explicitu128u16(val) ((uint16_t)RCL_128_LO64(val))
#define System_UInt128_op_Explicitu128u8(val) ((uint8_t)RCL_128_LO64(val))
#define System_UInt128_op_Explicitu128usize(val) ((uintptr_t)RCL_128_LO64(val))
#define System_UInt128_op_Explicitu128i64(val) ((int64_t)RCL_128_LO64(val))
#define System_UInt128_op_Explicitu128i32(val) ((int32_t)RCL_128_LO64(val))
#define System_UInt128_op_Explicitu128i16(val) ((int16_t)RCL_128_LO64(val))
#define System_UInt128_op_Explicitu128i8(val) ((int8_t)RCL_128_LO64(val))
#define System_UInt128_op_Explicitu128isize(val) ((intptr_t)RCL_128_LO64(val))

#define System_UInt128_op_Explicitu128f32(val) RCL_U128_TO_F32(val)
#define System_UInt128_op_Explicitu128f64(val) RCL_U128_TO_F64(val)

#define System_Int128_op_Expliciti128f32(val) RCL_I128_TO_F32(val)
#define System_Int128_op_Expliciti128f64(val) RCL_I128_TO_F64(val)

#define System_Int128_op_Expliciti128i8(val) ((int8_t)RCL_128_LO64(val))
#define System_Int128_op_Expliciti128i16(val) ((int16_t)RCL_128_LO64(val))
#define System_Int128_op_Expliciti128i32(val) ((int32_t)RCL_128_LO64(val))
#define System_Int128_op_Expliciti128i64(val) ((int64_t)RCL_128_LO64(val))
#define System_Int128_op_Expliciti128isize(val) ((intptr_t)RCL_128_LO64(val))
#define System_Int128_op_Expliciti128u8(val) ((uint8_t)RCL_128_LO64(val))
#define System_Int128_op_Expliciti128u16(val) ((uint16_t)RCL_128_LO64(val))
#define System_Int128_op_Expliciti128u32(val) ((uint32_t)RCL_128_LO64(val))
#define System_Int128_op_Expliciti128u64(val) ((uint64_t)RCL_128_LO64(val))
#define System_Int128_op_Expliciti128usize(val) ((uintptr_t)RCL_128_LO64(val))

#define System_UInt128_op_Explicitu128i128(val) RCL_128_AS_I(val)

#define System_UInt128_op_Expliciti8u128(val) RCL_U128_FROM_I64(val)
#define System_UInt128_op_Expliciti16u128(val) RCL_U128_FROM_I64(val)
#define System_UInt128_op_Expliciti32u128(val) RCL_U128_FROM_I64(val)
#define System_UInt128_op_Expliciti64u128(val) RCL_U128_FROM_I64(val)
#define System_Int128_op_Expliciti128u128(val) RCL_128_AS_U(val)
#ifndef NO_FLOAT
static inline rcl_u128 System_UInt128_op_Explicitf32u128(float val) {
    if(val < 0.0){
        return RCL_U128_C(0, 0);
    }else{
        return RCL_U128_FROM_F64(val);
    }
}
static inline rcl_u128 System_UInt128_op_Explicitf64u128(double val) {
    if(val < 0.0){
        return RCL_U128_C(0, 0);
    }else{
        return RCL_U128_FROM_F64(val);
    }
}
#endif

#define System_Int128_op_Explicitf64i128(val) RCL_I128_FROM_F64(val)
#define System_Int128_op_Explicitf32i128(val) RCL_I128_FROM_F64(val)

#define System_Int128_op_Impliciti8i128(val) RCL_I128_FROM_I64(val)
#define System_Int128_op_Implicitu8i128(val) RCL_I128_FROM_U64(val)
#define System_Int128_op_Impliciti16i128(val) RCL_I128_FROM_I64(val)
#define System_Int128_op_Implicitu16i128(val) RCL_I128_FROM_U64(val)
#define System_Int128_op_Impliciti32i128(val) RCL_I128_FROM_I64(val)
#define System_Int128_op_Implicitu32i128(val) RCL_I128_FROM_U64(val)
#define System_Int128_op_Impliciti64i128(val) RCL_I128_FROM_I64(val)
#define System_Int128_op_Implicitu64i128(val) RCL_I128_FROM_U64(val)
#define System_Int128_op_Implicitisizei128(val) RCL_I128_FROM_I64(val)
#define System_Int128_op_Implicitusizei128(val) RCL_I128_FROM_U64(val)

#define System_UInt128_op_Implicitu8u128(val) RCL_U128_FROM_U64(val)
#define System_UInt128_op_Implicitu16u128(val) RCL_U128_FROM_U64(val)
#define System_UInt128_op_Implicitu32u128(val) RCL_U128_FROM_U64(val)
#define System_UInt128_op_Implicitu64u128(val) RCL_U128_FROM_U64(val)
#define System_UInt128_op_Implicitusizeu128(val) RCL_U128_FROM_U64(val)

#define System_Int128_op_OnesComplementi128i128(val) RCL_I128_NOT(val)
#define System_UInt128_op_OnesComplementu128u128(val) RCL_U128_NOT(val)

#define System_Buffers_Binary_BinaryPrimitives_ReverseEndiannessi128i128(val) RCL_128_AS_I(rcl_bswap128(RCL_128_AS_U(val)))
#define System_Buffers_Binary_BinaryPrimitives_ReverseEndiannessu128u128 rcl_bswap128
#define System_Buffers_Binary_BinaryPrimitives_ReverseEndiannessi8i8(val) val

#define System_Buffers_Binary_BinaryPrimitives_ReverseEndiannessu64u64 __builtin_bswap64
#define System_Buffers_Binary_BinaryPrimitives_ReverseEndiannessi64i64(val) (int64_t) __builtin_bswap64((uint64_t)val)
#define System_Buffers_Binary_BinaryPrimitives_ReverseEndiannessu32u32 __builtin_bswap32
#define System_Buffers_Binary_BinaryPrimitives_ReverseEndiannessi32i32(val) (int32_t) __builtin_bswap32((uint32_t)val)
#define System_Buffers_Binary_BinaryPrimitives_ReverseEndiannessu16u16 __builtin_bswap16
#define System_Buffers_Binary_BinaryPrimitives_ReverseEndiannessi16i16(val) (int16_t) __builtin_bswap16((uint16_t)val)
/*Assumes a 64 bit OS.*/
#define System_Buffers_Binary_BinaryPrimitives_ReverseEndiannessisizeisize(val) (intptr_t) __builtin_bswap64((uint64_t)val)
#define System_Buffers_Binary_BinaryPrimitives_ReverseEndiannessusizeusize __builtin_bswap64
#if !(defined(__SDCC) || defined(__LCC__))
static inline int32_t System_Numerics_BitOperations_TrailingZeroCountusizei32(uintptr_t val) {if (val == 0) return sizeof(uintptr_t) * 8; return (int32_t) __builtin_ctzl((uint64_t)val);}
static inline int32_t System_Numerics_BitOperations_TrailingZeroCountu32i32(uint32_t val) {if (val == 0) return sizeof(uint32_t) * 8; return (int32_t) __builtin_ctzl((uint32_t)val);}
static inline int32_t System_Numerics_BitOperations_TrailingZeroCounti32i32(int32_t val) {if (val == 0) return sizeof(int32_t) * 8; return (int32_t) __builtin_ctzl((uint32_t)val);}
static inline int32_t System_Numerics_BitOperations_TrailingZeroCountu64i32(uint64_t val) {if (val == 0) return sizeof(uint64_t) * 8; return (int32_t) __builtin_ctzl((uint64_t)val);}
static inline rcl_u128 System_UInt128_TrailingZeroCountu128u128(rcl_u128 val) {
    if (RCL_128_LO64(val) == 0){
        if (RCL_128_HI64(val) == 0) return RCL_U128_FROM_U64(128);
        return RCL_U128_FROM_U64(System_Numerics_BitOperations_TrailingZeroCountu64i32(RCL_128_HI64(val)) + 64);
    }
    else{
        return RCL_U128_FROM_U64(System_Numerics_BitOperations_TrailingZeroCountu64i32(RCL_128_LO64(val)));
    }
}
static inline int32_t System_Numerics_BitOperations_LeadingZeroCountu64i32(uint64_t val) { if (val == 0) return 64; return __builtin_clzl(val); }
static inline int32_t System_Numerics_BitOperations_LeadingZeroCountusizei32(uintptr_t val) { if (val == 0) return sizeof(uintptr_t) * 8; return __builtin_clzl((uint64_t)val); }
#define System_Numerics_BitOperations_LeadingZeroCountisizei32(val) System_Numerics_BitOperations_LeadingZeroCountusizei32((uintptr_t)(val))
#define System_Numerics_BitOperations_LeadingZeroCounti64i32(val) System_Numerics_BitOperations_LeadingZeroCountu64i32((uint64_t)(val))
#endif

/* The count of set bits. tcc calls a function of its runtime library for the builtin, so there it is the
   processor's own instruction, which every x86-64 processor since 2008 has. */
#if defined(__TINYC__) && defined(__x86_64__)
#define RCL_POPCOUNT(val) \
    ({ uint64_t rcl_bits = (val); __asm__("popcnt %0, %0" : "+r"(rcl_bits) : : "cc"); (int32_t)rcl_bits; })
#else
#define RCL_POPCOUNT(val) __builtin_popcountll(val)
#endif
#define System_Numerics_BitOperations_PopCountusizei32(val) RCL_POPCOUNT((uint64_t)(val))
#define System_Numerics_BitOperations_PopCountu32i32(val) RCL_POPCOUNT((uint32_t)(val))
#define System_Numerics_BitOperations_PopCountu64i32(val) RCL_POPCOUNT((uint64_t)(val))
#ifndef __SDCC
static inline rcl_u128 System_UInt128_PopCountu128u128(rcl_u128 val) {
    return RCL_U128_FROM_U64(RCL_POPCOUNT(RCL_128_LO64(val)) + RCL_POPCOUNT(RCL_128_HI64(val)));
}
#endif

#define System_Console_WriteLinev() printf("\n")
#define System_Console_WriteLinestv(msg) printf("%s\n", msg)
#define System_Console_WriteLinef64v(val) printf("%f\n", val)

#define System_Console_Writeu64v(val) printf("%d", val)

#define System_String_Concatststst(a, b) a b
#define System_String_Concatstststst(a, b, c) a b c
#define System_String_Concatststststst(a, b, c, d) a b c d
static inline void System_Console_WriteLineu64v(uint64_t arg)
{
    printf("%lu\n", arg);
}
static inline void System_Console_WriteLinei64v(int64_t arg)
{
    printf("%ld\n", arg);
}
#define System_Console_WriteLineu32v(arg) printf("%u\n", arg)
static inline void System_Console_WriteLinei32v(int32_t arg)
{
    printf("%u\n", arg);
}
int execvp(void *file, void *argv);

#define System_UIntPtr_get_MaxValueusize() UINTPTR_MAX
#define System_UIntPtr_get_MinValueusize() ((uintptr_t)0)

#define System_IntPtr_get_MaxValueisize() INTPTR_MAX
#define System_IntPtr_get_MinValueisize() INTPTR_MIN

#define System_Exception__ctor14System_Runtime16System_Exceptionsv
#define System_Exception__ctorp14System_Runtime16System_Exceptionsv
/* An exception made with a message is thrown where the program cannot go on: the message says why it ends. */
#define System_Exception__ctorp14System_Runtime16System_Exceptionstv(message) fprintf(stderr, "%s\n", message)
#ifndef NO_FLOAT
static inline float System_Single_Clampf32f32f32f32(float d, float min, float max)
{
    const float t = d < min ? min : d;
    return t > max ? max : t;
}
static inline double System_Double_Clampf64f64f64f64(double d, double min, double max)
{
    const double t = d < min ? min : d;
    return t > max ? max : t;
}
static inline double System_Double_FusedMultiplyAddf64f64f64f64(double left, double right, double addend)
{
    return left * right + addend;
}
#endif 
#define System_Type_GetTypeFromHandle14System_Runtime24System_RuntimeTypeHandle14System_Runtime11System_Type
#define System_Type_GetTypeFromHandlep14System_Runtime24System_RuntimeTypeHandle14System_Runtime11System_Type
#define System_Object_GetHashCode14System_Runtime11System_Typei32
#define System_Object_GetHashCodep14System_Runtime11System_Typei32

#define System_Int128_get_MinValuei128() RCL_I128_C(0x7fffffffffffffffuLL, 0xffffffffffffffffuLL)
#ifndef NO_FLOAT
static inline float System_Single_MaxNumberf32f32f32(float a, float b)
{
    if (a != a) return b;
    if (b != b) return a;
    if (a > b)
        return a;
    else
        return b;
}
static inline double System_Double_MaxNumberf64f64f64(double a, double b)
{
    if (a != a) return b;
    if (b != b) return a;
    if (a > b)
        return a;
    else
        return b;
}
static inline float System_Single_MinNumberf32f32f32(float a, float b)
{
    if (a != a) return b;
    if (b != b) return a;
    if (a < b)
        return a;
    else
        return b;
}
static inline double System_Double_MinNumberf64f64f64(double a, double b)
{
    if (a != a) return b;
    if (b != b) return a;
    if (a < b)
        return a;
    else
        return b;
}
static inline float System_Single_FusedMultiplyAddf32f32f32f32(float left, float right, float addend)
{
    return left * right + addend;
}
static inline float System_Single_CopySignf32f32f32(float mag, float sign)
{
    if (sign > 0)
    {
        if (mag > 0)
            return mag;
        else
            return -mag;
    }
    else
    {
        if (mag > 0)
            return -mag;
        else
            return mag;
    }
}
static inline double System_Double_CopySignf64f64f64(double mag, double sign)
{
    if (sign > 0)
    {
        if (mag > 0)
            return mag;
        else
            return -mag;
    }
    else
    {
        if (mag > 0)
            return -mag;
        else
            return mag;
    }
}
#endif
BUILTIN_UNSUPORTED(System_MathF_Truncatef32f32,float,(float val))
double fabsf64(double val);
#define System_Single_Cosf32f32(x) ((float)cos(x))
#define System_Double_Cosf64f64 cos
#define System_Single_Sinf32f32(x) ((float)sin(x))
#define System_Double_Sinf64f64 sin
#define System_Double_Absf64f64 fabsf64
#define System_Single_Absf32f32 fabsf32
#define System_Single_Sqrtf32f32(x) (float)sqrt((double)x)
#define System_MathF_Sqrtf32f32(x) (float)sqrt((double)x)
#define System_Double_Sqrtf64f64 sqrt
#define System_MathF_Sqrtf64f64 sqrt
#define System_Single_Floorf32f32(x) (float)floor((double)x)
#define System_Single_Ceilingf32f32(x) (float)ceil((double)x)
#define System_MathF_Roundf32f32(x) (float)round((double)x)
#define System_Single_Powf32f32f32(a, b) (float)pow(a, b)
#define System_Single_Powf64f64f64 pow
#define System_Double_Powf64f64f64 pow
#define System_Int128_get_Zeroi128(v) RCL_I128_C(0, 0)
#define System_UInt128_get_Zerou128(v) RCL_U128_C(0, 0)
#define System_Math_Minisizeisizeisize(x, y) (((x) < (y)) ? (x) : (y))
#define System_Math_Maxisizeisizeisize(x, y) (((x) > (y)) ? (x) : (y))
#define System_Math_Minusizeusizeusize(x, y) (((x) < (y)) ? (x) : (y))
#define System_Math_Maxusizeusizeusize(x, y) (((x) > (y)) ? (x) : (y))
#define System_Math_Mini8i8i8(x, y) (((x) < (y)) ? (x) : (y))
#define System_Math_Maxi8i8i8(x, y) (((x) > (y)) ? (x) : (y))
#define System_Math_Mini16i16i16(x, y) (((x) < (y)) ? (x) : (y))
#define System_Math_Maxi16i16i16(x, y) (((x) > (y)) ? (x) : (y))
#define System_Math_Mini32i32i32(x, y) (((x) < (y)) ? (x) : (y))
#define System_Math_Maxi32i32i32(x, y) (((x) > (y)) ? (x) : (y))
#define System_Math_Mini64i64i64(x, y) (((x) < (y)) ? (x) : (y))
#define System_Math_Maxi64i64i64(x, y) (((x) > (y)) ? (x) : (y))
#define System_Math_Minu8u8u8(x, y) (((x) < (y)) ? (x) : (y))
#define System_Math_Maxu8u8u8(x, y) (((x) > (y)) ? (x) : (y))
#define System_Math_Minu16u16u16(x, y) (((x) < (y)) ? (x) : (y))
#define System_Math_Maxu16u16u16(x, y) (((x) > (y)) ? (x) : (y))
#define System_Math_Maxu32u32u32(x, y) (((x) > (y)) ? (x) : (y))
#define System_Math_Minu64u64u64(x, y) (((x) < (y)) ? (x) : (y))
#define System_Math_Maxu64u64u64(x, y) (((x) > (y)) ? (x) : (y))
#ifndef __LCC__
typedef struct TSWData
{
    void *start_routine;
    void *arg;
} TSWData;
#ifdef RCL_UNIT
/* One object of a program whose crates are each compiled on their own. What an object has to run before the
   program does (the initialisers of its statics, of its thread-locals, and its own start-up functions) it
   registers when it is loaded; `main` runs all of it, and every new thread runs the thread-local part. */
typedef struct rcl_unit
{
    void (*statics)(void);
    void (*thread)(void);
    void (*init)(void);
    struct rcl_unit *next;
} rcl_unit;
#ifdef MAIN_FILE
rcl_unit *rcl_units;
void rcl_register(rcl_unit *unit)
{
    unit->next = rcl_units;
    rcl_units = unit;
}
void rcl_thread_start(void)
{
    for (rcl_unit *unit = rcl_units; unit; unit = unit->next)
        if (unit->thread)
            unit->thread();
}
static void rcl_start(void)
{
    for (rcl_unit *unit = rcl_units; unit; unit = unit->next)
        if (unit->statics)
            unit->statics();
    rcl_thread_start();
    for (rcl_unit *unit = rcl_units; unit; unit = unit->next)
        if (unit->init)
            unit->init();
}
#else
void rcl_register(rcl_unit *unit);
void rcl_thread_start(void);
#endif
static inline void rcl_thread_init(void) { rcl_thread_start(); }
#else
void _tcctor();
static inline void rcl_thread_init(void)
{
    _tcctor();
}
#endif
static inline void *thread_start_wrapper(TSWData *data)
{
    rcl_thread_init();
    void *(*start_routine)(void *) = (void *)data->start_routine;
    void *arg = data->arg;
    free(data);
    return start_routine(arg);
}
#endif
#if !(defined(__SDCC) || defined(__LCC__))
int32_t pthread_create(void *thread,
                       void *attr,
                       void *(*start_routine)(void *),
                       void *threadarg);
static inline int32_t pthread_create_wrapper(void *thread,
                               void *attr,
                               void *start_routine,
                               void *arg)
{
    TSWData *data = (TSWData*)malloc(sizeof(TSWData));
    data->start_routine = start_routine;
    data->arg = arg;

    return pthread_create(thread, attr, (void *)thread_start_wrapper, data);
}
#define pthread_create pthread_create_alias
#endif
#ifndef NO_FLOAT
double exp(double);
double exp2(double);
static inline float System_Single_Exp2f32f32(float input){
    return exp2(input);
}
static inline double System_Double_Exp2f64f64(double input){
    return exp2(input);
}
static inline float System_Single_Expf32f32(float input){
    return exp(input);
}
static inline double System_Double_Expf64f64(double input){
    return exp(input);
}
static inline float System_Single_Log2f32f32(float input){
    return log2f(input);
}
static inline float System_Double_Log2f64f64(float input){
    return log2(input);
}
static inline float System_Single_Log10f32f32(float input){
    return log10f(input);
}
static inline float System_Double_Log10f64f64(float input){
    return log10(input);
}
static inline float System_Single_Logf32f32(float input){
    return logf(input);
}
static inline float System_Double_Logf64f64(float input){
    return log(input);
}
#endif 
#define System_Math_Roundf64f64(input) round(input)
#define System_Math_Floorf64f64(input) floor(input)
#define System_Math_Sqrtf64f64(input) sqrt(input)
#define System_Math_Ceilingf64f64(input) ceil(input)
#define System_Double_Ceilingf64f64(input) ceil(input)
#define System_MathF_Ceilingf32f32(input) (float)ceil((double)input)
#define System_Math_Floorf64f64(input) floor(input)
#define System_Double_Floorf64f64(input) floor(input)
#define System_MathF_Floorf32f32(input) (float)floor((double)input)
#define System_Math_Truncatef64f64(input) trunc(input)
#define System_Double_Truncatef64f64(input) trunc(input)
#define System_Single_Truncatef32f32(input) (float)trunc((double)input)
/* Atomics: Interlocked.CompareExchange and Interlocked.Exchange for every integer width.
   gcc, clang and tcc all have the generic __atomic_compare_exchange and __atomic_exchange builtins for objects of
   1, 2, 4 and 8 bytes. Every operation is sequentially consistent (order 5), which is right for any ordering asked.
   CompareExchange returns the value seen: the comparand when it exchanged, the other value when it did not. */
#if defined(__TINYC__) && defined(__x86_64__)
/* tcc calls a function of its runtime library for each builtin and inlines no function, so there both are the
   processor's own instructions, written where they are used. */
#define RCL_CAS(TYPE, addr, value, comparand) \
    ({ TYPE rcl_seen = (TYPE)(comparand); TYPE rcl_new = (TYPE)(value); TYPE *rcl_at = (TYPE *)(addr); \
       __asm__ volatile("lock; cmpxchg %2, (%1)" : "+a"(rcl_seen) : "r"(rcl_at), "r"(rcl_new) : "memory", "cc"); \
       rcl_seen; })
#define RCL_SWAP(TYPE, addr, value) \
    ({ TYPE rcl_new = (TYPE)(value); TYPE *rcl_at = (TYPE *)(addr); \
       __asm__ volatile("xchg %0, (%1)" : "+r"(rcl_new) : "r"(rcl_at) : "memory"); \
       rcl_new; })
#define System_Threading_Interlocked_CompareExchangeru8u8u8u8(addr, value, comparand) RCL_CAS(uint8_t, addr, value, comparand)
#define System_Threading_Interlocked_Exchangeru8u8u8(addr, value) RCL_SWAP(uint8_t, addr, value)
#define System_Threading_Interlocked_CompareExchangeri8i8i8i8(addr, value, comparand) RCL_CAS(int8_t, addr, value, comparand)
#define System_Threading_Interlocked_Exchangeri8i8i8(addr, value) RCL_SWAP(int8_t, addr, value)
#define System_Threading_Interlocked_CompareExchangeru16u16u16u16(addr, value, comparand) RCL_CAS(uint16_t, addr, value, comparand)
#define System_Threading_Interlocked_Exchangeru16u16u16(addr, value) RCL_SWAP(uint16_t, addr, value)
#define System_Threading_Interlocked_CompareExchangeri16i16i16i16(addr, value, comparand) RCL_CAS(int16_t, addr, value, comparand)
#define System_Threading_Interlocked_Exchangeri16i16i16(addr, value) RCL_SWAP(int16_t, addr, value)
#define System_Threading_Interlocked_CompareExchangeru32u32u32u32(addr, value, comparand) RCL_CAS(uint32_t, addr, value, comparand)
#define System_Threading_Interlocked_Exchangeru32u32u32(addr, value) RCL_SWAP(uint32_t, addr, value)
#define System_Threading_Interlocked_CompareExchangeri32i32i32i32(addr, value, comparand) RCL_CAS(int32_t, addr, value, comparand)
#define System_Threading_Interlocked_Exchangeri32i32i32(addr, value) RCL_SWAP(int32_t, addr, value)
#define System_Threading_Interlocked_CompareExchangeru64u64u64u64(addr, value, comparand) RCL_CAS(uint64_t, addr, value, comparand)
#define System_Threading_Interlocked_Exchangeru64u64u64(addr, value) RCL_SWAP(uint64_t, addr, value)
#define System_Threading_Interlocked_CompareExchangeri64i64i64i64(addr, value, comparand) RCL_CAS(int64_t, addr, value, comparand)
#define System_Threading_Interlocked_Exchangeri64i64i64(addr, value) RCL_SWAP(int64_t, addr, value)
#define System_Threading_Interlocked_CompareExchangerusizeusizeusizeusize(addr, value, comparand) RCL_CAS(uintptr_t, addr, value, comparand)
#define System_Threading_Interlocked_Exchangerusizeusizeusize(addr, value) RCL_SWAP(uintptr_t, addr, value)
#define System_Threading_Interlocked_CompareExchangerisizeisizeisizeisize(addr, value, comparand) RCL_CAS(intptr_t, addr, value, comparand)
#define System_Threading_Interlocked_Exchangerisizeisizeisize(addr, value) RCL_SWAP(intptr_t, addr, value)
#define RCL_INTERLOCKED(TYPE, NAME)
#elif !(defined(__SDCC) || defined(__LCC__))
#define RCL_INTERLOCKED(TYPE, NAME) \
static inline TYPE System_Threading_Interlocked_CompareExchanger##NAME##NAME##NAME##NAME(TYPE *addr, TYPE value, TYPE comparand) \
{ \
    __atomic_compare_exchange(addr, &comparand, &value, 0, 5, 5); \
    return comparand; \
} \
static inline TYPE System_Threading_Interlocked_Exchanger##NAME##NAME##NAME(TYPE *addr, TYPE value) \
{ \
    TYPE old; \
    __atomic_exchange(addr, &value, &old, 5); \
    return old; \
}
#else
/* WARNING! Assumes a single-threaded, no-interrupt eviroment! */
#define RCL_INTERLOCKED(TYPE, NAME) \
static inline TYPE System_Threading_Interlocked_CompareExchanger##NAME##NAME##NAME##NAME(TYPE *addr, TYPE value, TYPE comparand) \
{ \
    TYPE old = *addr; \
    if (old == comparand) *addr = value; \
    return old; \
} \
static inline TYPE System_Threading_Interlocked_Exchanger##NAME##NAME##NAME(TYPE *addr, TYPE value) \
{ \
    TYPE old = *addr; \
    *addr = value; \
    return old; \
}
#endif
RCL_INTERLOCKED(uint8_t, u8)
RCL_INTERLOCKED(int8_t, i8)
RCL_INTERLOCKED(uint16_t, u16)
RCL_INTERLOCKED(int16_t, i16)
RCL_INTERLOCKED(uint32_t, u32)
RCL_INTERLOCKED(int32_t, i32)
RCL_INTERLOCKED(uint64_t, u64)
RCL_INTERLOCKED(int64_t, i64)
RCL_INTERLOCKED(uintptr_t, usize)
RCL_INTERLOCKED(intptr_t, isize)
/* A full memory barrier: an exchange on the thread's own stack. */
static inline void System_Threading_Thread_MemoryBarrierv()
{
    uintptr_t slot = 0;
    (void)System_Threading_Interlocked_Exchangerusizeusizeusize(&slot, 1);
}
/* The instruction `lock not`: every bit of a word in memory is flipped in one step. Code runs it on a word of
   its own stack for the other thing it does, which is all a full memory barrier does. */
static inline void rcl_asm_lock_not_u32(void *at)
{
    uint32_t seen = *(uint32_t *)at;
    while (System_Threading_Interlocked_CompareExchangeru32u32u32u32((uint32_t *)at, ~seen, seen) != seen)
        seen = *(uint32_t *)at;
}
static inline void rcl_asm_lock_not_u64(void *at)
{
    uint64_t seen = *(uint64_t *)at;
    while (System_Threading_Interlocked_CompareExchangeru64u64u64u64((uint64_t *)at, ~seen, seen) != seen)
        seen = *(uint64_t *)at;
}
/* The instruction `syscall`, through the C library's function of that name. The library turns a failure into -1
   and the error into errno; the kernel's own answer, the negated error, is put back, and errno is left as it was. */
#if defined(__linux__)
extern long rcl_libc_syscall(long number, ...) __asm__("syscall");
extern int *rcl_libc_errno(void) __asm__("__errno_location");
static inline uintptr_t rcl_asm_syscall(uintptr_t number, uintptr_t a0, uintptr_t a1, uintptr_t a2, uintptr_t a3, uintptr_t a4, uintptr_t a5)
{
    int *error = rcl_libc_errno();
    int before = *error;
    long answer = rcl_libc_syscall((long)number, a0, a1, a2, a3, a4, a5);
    if (answer == -1)
        answer = -(long)*error;
    *error = before;
    return (uintptr_t)answer;
}
#endif
static inline uint32_t System_Threading_Interlocked_Addru32u32u32(uint32_t *addr, uint32_t addend)
{
    eprintf("Can't System_Threading_Interlocked_Addru32u32u32 yet.\n");
    abort();
}
static inline uint32_t System_UInt32_RotateLeftu32i32u32(uint32_t val, int32_t amount)
{
    amount = amount % (sizeof(uint32_t)*8);
    if(amount == 0) return val;
    return ((val << amount) | (val >> ( (sizeof(uint32_t)*8) - amount)));
}
static inline uintptr_t System_UIntPtr_RotateLeftusizei32usize(uintptr_t val, uintptr_t amount)
{
     amount = amount % (sizeof(uintptr_t)*8);
      if(amount == 0) return val;
    return ((val << amount) | (val >> ( (sizeof(uintptr_t)*8) - amount)));
}

static inline uint16_t System_UInt16_RotateRightu16i32u16(uint16_t val, int32_t amount)
{
   amount = amount % 16;
    if(amount == 0) return val;
    return ((val >> amount) | (val << (16 - amount)));
}
static inline uint16_t System_UInt16_RotateLeftu16i32u16(uint16_t val, int32_t amount)
{
    amount = amount % 16;
     if(amount == 0) return val;
    return ((val << amount) | (val >> (16 - amount)));
}
static inline uint32_t System_UInt32_RotateRightu32i32u32(uint32_t val, int32_t amount)
{
    amount = amount % (sizeof(uint32_t) * 8);
     if(amount == 0) return val;
    return (val >> amount) | (val << ((sizeof(uint32_t) * 8) - amount));
}
static inline uintptr_t System_UIntPtr_RotateRightusizei32usize(uintptr_t val, int32_t amount)
{
    amount = amount % (sizeof(uintptr_t) * 8);
     if(amount == 0) return val;
    return (val >> amount) | (val << ((sizeof(uintptr_t) * 8) - amount));
}
static inline uint8_t System_Byte_RotateRightu8i32u8(uint8_t val, int32_t amount)
{
    amount = amount % 8;
     if(amount == 0) return val;
    return (val >> amount) | (val << (8 - amount));
}
static inline uint64_t System_UInt64_RotateRightu64i32u64(uint64_t val, int32_t amount)
{
    amount = amount % 64;
     if(amount == 0) return val;
    return (val >> amount) | (val << (64 - amount));
}
static inline rcl_u128 System_UInt128_RotateLeftu128i32u128(rcl_u128 val, int32_t amount)
{
    amount = amount % 128;
     if(amount == 0) return val;
    return RCL_U128_OR(RCL_U128_SHL(val, amount), RCL_U128_SHR(val, 128 - amount));
}
static inline uint64_t System_UInt64_RotateLeftu64i32u64(uint64_t val, int32_t amount)
{
    amount = amount % 64;
     if(amount == 0) return val;
    return (val << amount) | (val >> (64 - amount));
}
static inline rcl_u128 System_UInt128_RotateRightu128i32u128(rcl_u128 val, int32_t amount)
{
    amount = amount % 128;
     if(amount == 0) return val;
    return RCL_U128_OR(RCL_U128_SHR(val, amount), RCL_U128_SHL(val, 128 - amount));
}
static inline uint8_t System_Byte_RotateLeftu8i32u8(uint8_t val, int32_t amount)
{
     amount = amount % (sizeof(uint8_t)*8);
      if(amount == 0) return val;
    return ((val << amount) | (val >> ( (sizeof(uint8_t)*8) - amount)));
}
#if !(defined(__SDCC) || defined(__LCC__))
static inline rcl_u128 System_UInt128_LeadingZeroCountu128u128(rcl_u128 val) {
    if (RCL_128_HI64(val) == 0){
        if (RCL_128_LO64(val) == 0) return RCL_U128_FROM_U64(128);
        return RCL_U128_FROM_U64(System_Numerics_BitOperations_LeadingZeroCountu64i32(RCL_128_LO64(val)) + 64);
    }
    else{
        return RCL_U128_FROM_U64(System_Numerics_BitOperations_LeadingZeroCountu64i32(RCL_128_HI64(val)));
    }
}
#define System_Int128_LeadingZeroCounti128i128(val) RCL_128_AS_I(System_UInt128_LeadingZeroCountu128u128(RCL_128_AS_U(val)))
#endif
static inline uint32_t System_Math_Minu32u32u32(uint32_t lhs, uint32_t rhs)
{
    if (lhs > rhs)
    {
        return rhs;
    }
    else
    {
        return lhs;
    }
}
static inline int32_t System_Math_Clampi32i32i32i32(int32_t val, int32_t min, int32_t max)
{
    if (val > max)
    {
        return max;
    }
    else if (val < min)
    {
        return min;
    }
    else
    {
        return val;
    }
}
static inline int64_t System_Math_Clampi64i64i64i64(int64_t val, int64_t min, int64_t max)
{
    if (val > max)
    {
        return max;
    }
    else if (val < min)
    {
        return min;
    }
    else
    {
        return val;
    }
}

static inline rcl_i128 System_Int128_Clampi128i128i128i128(rcl_i128 val, rcl_i128 min, rcl_i128 max)
{
    if (RCL_I128_GT(val, max))
    {
        return max;
    }
    else if (RCL_I128_LT(val, min))
    {
        return min;
    }
    else
    {
        return val;
    }
}
#define System_Int128_get_MaxValuei128() RCL_I128_C(0x8000000000000000uLL, 0)
#ifndef __SDCC
#ifdef MAIN_FILE
int argc;
char **argv;
#else
extern int argc;
extern char **argv;
#endif
static inline char **System_Environment_GetCommandLineArgsa1st() { return argv; }
static inline intptr_t rcl_argc(void) { return argc; }
static inline void *rcl_argv(void) { return argv; }
static inline uintptr_t ld_len(void *arr)
{
    void **elem = (void **)arr;
    uintptr_t len = 0;
    while (*elem != 0)
    {
        len += 1;
        elem += 1;
    }
    return len;
}
static inline intptr_t System_Runtime_InteropServices_Marshal_StringToCoTaskMemUTf64stisize(char *str)
{
    uintptr_t len = strlen(str);
    char *ptr = (char *)malloc(len + 1);
    memcpy(ptr, str, len + 1);
    return len;
}
#endif
float fabsf32(float input);
#ifdef FLT16_MIN
#define System_Half_op_Explicitf32f2(f)(_Float16)(f)
#endif
#define TYPEDEF_SIMDVEC(TYPE, MANGLED, SIZE) \
    typedef struct __simdvec##MANGLED##_##SIZE  \
    {                                        \
        TYPE arr[SIZE];                      \
    } __simdvec##MANGLED##_##SIZE;
#define TYPEDEF_SIMDVECS_TYPE(TYPE, MANGLED) TYPEDEF_SIMDVEC(TYPE, MANGLED, 2) TYPEDEF_SIMDVEC(TYPE, MANGLED, 4) TYPEDEF_SIMDVEC(TYPE, MANGLED, 8) TYPEDEF_SIMDVEC(TYPE, MANGLED, 16) TYPEDEF_SIMDVEC(TYPE, MANGLED, 32) TYPEDEF_SIMDVEC(TYPE, MANGLED, 64)
TYPEDEF_SIMDVECS_TYPE(int8_t, i8)
TYPEDEF_SIMDVECS_TYPE(int16_t, i16)
TYPEDEF_SIMDVECS_TYPE(int32_t, i32)
TYPEDEF_SIMDVECS_TYPE(int64_t, i64)
TYPEDEF_SIMDVECS_TYPE(uint8_t, u8)
TYPEDEF_SIMDVECS_TYPE(uint16_t, u16)
TYPEDEF_SIMDVECS_TYPE(uint32_t, u32)
TYPEDEF_SIMDVECS_TYPE(uint64_t, u64)
TYPEDEF_SIMDVECS_TYPE(_Float16, f16)
TYPEDEF_SIMDVECS_TYPE(float, f32)
TYPEDEF_SIMDVECS_TYPE(double, f64)

/* A vector operation is written in place of each call to it by a compiler that does so: with a call for every
   addition of two vectors, vector code is mostly calls. tcc writes nothing in place. */
#if (defined(__GNUC__) || defined(__clang__)) && !defined(__TINYC__)
#define RCL_INLINE static inline __attribute__((always_inline))
#else
#define RCL_INLINE static inline
#endif
/* Vector operations. A vector is a struct that holds its elements, and every operation is a loop over them.
   Each function takes the address its result goes to and the address of each operand, whether a vector or a
   scalar, then `n`, the element count of the first operand, and `m`, that of the result. */
#define RCL_SIMD_SIGNED(T) ((T)-1 < (T)0)
#define RCL_SIMD_BITS(T) (sizeof(T) * 8)
#define RCL_SIMD_MAX(T) (RCL_SIMD_SIGNED(T) ? (T)(((uint64_t)1 << (RCL_SIMD_BITS(T) - 1)) - 1) : (T)~(T)0)
#define RCL_SIMD_MIN(T) (RCL_SIMD_SIGNED(T) ? (T)((uint64_t)1 << (RCL_SIMD_BITS(T) - 1)) : (T)0)
RCL_INLINE int64_t rcl_simd_saturate_signed(int64_t x, int64_t y, int subtract, unsigned bits) {
    int64_t max = (int64_t)(((uint64_t)1 << (bits - 1)) - 1), min = -max - 1;
    int64_t r = (int64_t)(subtract ? (uint64_t)x - (uint64_t)y : (uint64_t)x + (uint64_t)y);
    /* Only 64-bit elements can leave the 64 bits the sum is computed in. */
    if (subtract ? ((x ^ y) & (x ^ r)) < 0 : ((x ^ r) & (y ^ r)) < 0) return x < 0 ? min : max;
    return r < min ? min : r > max ? max : r;
}
RCL_INLINE uint64_t rcl_simd_saturate_unsigned(uint64_t x, uint64_t y, int subtract, unsigned bits) {
    uint64_t max = bits == 64 ? ~(uint64_t)0 : ((uint64_t)1 << bits) - 1;
    if (subtract) return x < y ? 0 : x - y;
    return x + y < x || x + y > max ? max : x + y;
}
#define RCL_SIMD_SATURATE(T, SUBTRACT) (RCL_SIMD_SIGNED(T) \
    ? (T)rcl_simd_saturate_signed((int64_t)x, (int64_t)y, SUBTRACT, RCL_SIMD_BITS(T)) \
    : (T)rcl_simd_saturate_unsigned((uint64_t)x, (uint64_t)y, SUBTRACT, RCL_SIMD_BITS(T)))
RCL_INLINE uint64_t rcl_simd_bswap(uint64_t v, unsigned bits) {
    uint64_t r = 0;
    for (unsigned i = 0; i < bits; i += 8) r |= ((v >> i) & 0xff) << (bits - 8 - i);
    return r;
}
RCL_INLINE uint64_t rcl_simd_bitreverse(uint64_t v, unsigned bits) {
    uint64_t r = 0;
    for (unsigned i = 0; i < bits; i++) r |= ((v >> i) & 1) << (bits - 1 - i);
    return r;
}
RCL_INLINE uint64_t rcl_simd_ctlz(uint64_t v, unsigned bits) {
    unsigned zeros = 0;
    while (zeros < bits && !((v >> (bits - 1 - zeros)) & 1)) zeros++;
    return zeros;
}
RCL_INLINE uint64_t rcl_simd_cttz(uint64_t v, unsigned bits) {
    unsigned zeros = 0;
    while (zeros < bits && !((v >> zeros) & 1)) zeros++;
    return zeros;
}
RCL_INLINE uint64_t rcl_simd_ctpop(uint64_t v, unsigned bits) {
    unsigned ones = 0;
    for (unsigned i = 0; i < bits; i++) ones += (v >> i) & 1;
    return ones;
}
/* A float as the integer `T`, the way Rust's `as` converts it: out of range is the nearest bound, NaN is zero. */
#define RCL_SIMD_FLOAT_TO_INT(T) (x != x ? (T)0 : x <= (double)RCL_SIMD_MIN(T) ? RCL_SIMD_MIN(T) : x >= (double)RCL_SIMD_MAX(T) ? RCL_SIMD_MAX(T) : (T)x)
#define RCL_SIMD_UNARY(NAME, T, R, EXPR) \
    RCL_INLINE void rcl_simd_##NAME(void *res, void *a, uintptr_t n, uintptr_t m) { \
        (void)m; \
        for (uintptr_t i = 0; i < n; i++) { T x = ((T *)a)[i]; ((R *)res)[i] = (R)(EXPR); } \
    }
#define RCL_SIMD_BINARY(NAME, T, R, EXPR) \
    RCL_INLINE void rcl_simd_##NAME(void *res, void *a, void *b, uintptr_t n, uintptr_t m) { \
        (void)m; \
        for (uintptr_t i = 0; i < n; i++) { T x = ((T *)a)[i]; T y = ((T *)b)[i]; ((R *)res)[i] = (R)(EXPR); } \
    }
/* A reduction folds the elements into one value, `x`; an ordered one starts from a given value. */
#define RCL_SIMD_REDUCE(NAME, T, EXPR) \
    RCL_INLINE void rcl_simd_reduce_##NAME(void *res, void *a, uintptr_t n, uintptr_t m) { \
        (void)m; \
        T x = ((T *)a)[0]; \
        for (uintptr_t i = 1; i < n; i++) { T y = ((T *)a)[i]; x = (T)(EXPR); } \
        *(T *)res = x; \
    }
#define RCL_SIMD_REDUCE_ORDERED(NAME, T, EXPR) \
    RCL_INLINE void rcl_simd_reduce_##NAME(void *res, void *a, void *start, uintptr_t n, uintptr_t m) { \
        (void)m; \
        T x = *(T *)start; \
        for (uintptr_t i = 0; i < n; i++) { T y = ((T *)a)[i]; x = (T)(EXPR); } \
        *(T *)res = x; \
    }
/* What every element type has. `M` is the signed integer of the element's width, which a comparison fills with
   ones or zeros. A mask given as bits has the bit of element `i` at bit `i % 8` of byte `i / 8`. */
#define RCL_SIMD_ANY(N, T, M) \
    RCL_SIMD_BINARY(eq_##N, T, M, -(M)(x == y)) \
    RCL_SIMD_BINARY(ne_##N, T, M, -(M)(x != y)) \
    RCL_SIMD_BINARY(lt_##N, T, M, -(M)(x < y)) \
    RCL_SIMD_BINARY(le_##N, T, M, -(M)(x <= y)) \
    RCL_SIMD_BINARY(gt_##N, T, M, -(M)(x > y)) \
    RCL_SIMD_BINARY(ge_##N, T, M, -(M)(x >= y)) \
    RCL_INLINE void rcl_simd_splat_##N(void *res, void *val, uintptr_t n, uintptr_t m) { \
        (void)n; \
        for (uintptr_t i = 0; i < m; i++) ((T *)res)[i] = *(T *)val; \
    } \
    RCL_INLINE void rcl_simd_extract_##N(void *res, void *a, void *idx, uintptr_t n, uintptr_t m) { \
        (void)n; (void)m; \
        *(T *)res = ((T *)a)[*(uint32_t *)idx]; \
    } \
    RCL_INLINE void rcl_simd_insert_##N(void *res, void *a, void *idx, void *val, uintptr_t n, uintptr_t m) { \
        (void)m; \
        for (uintptr_t i = 0; i < n; i++) ((T *)res)[i] = ((T *)a)[i]; \
        ((T *)res)[*(uint32_t *)idx] = *(T *)val; \
    } \
    RCL_INLINE void rcl_simd_shuffle_##N(void *res, void *a, void *b, void *idx, uintptr_t n, uintptr_t m) { \
        for (uintptr_t i = 0; i < m; i++) { \
            uint32_t at = ((uint32_t *)idx)[i]; \
            ((T *)res)[i] = at < n ? ((T *)a)[at] : ((T *)b)[at - n]; \
        } \
    } \
    RCL_INLINE void rcl_simd_select_bitmask_##N(void *res, void *bits, void *a, void *b, uintptr_t n, uintptr_t m) { \
        (void)n; \
        for (uintptr_t i = 0; i < m; i++) \
            ((T *)res)[i] = (((uint8_t *)bits)[i / 8] >> (i % 8)) & 1 ? ((T *)a)[i] : ((T *)b)[i]; \
    }
#define RCL_SIMD_INT(N, T, U, M) \
    RCL_SIMD_ANY(N, T, M) \
    RCL_SIMD_BINARY(add_##N, T, T, (uint64_t)x + (uint64_t)y) \
    RCL_SIMD_BINARY(sub_##N, T, T, (uint64_t)x - (uint64_t)y) \
    RCL_SIMD_BINARY(mul_##N, T, T, (uint64_t)x * (uint64_t)y) \
    RCL_SIMD_BINARY(div_##N, T, T, x / y) \
    RCL_SIMD_BINARY(rem_##N, T, T, x % y) \
    RCL_SIMD_BINARY(and_##N, T, T, x & y) \
    RCL_SIMD_BINARY(or_##N, T, T, x | y) \
    RCL_SIMD_BINARY(xor_##N, T, T, x ^ y) \
    RCL_SIMD_BINARY(shl_##N, T, T, (uint64_t)x << ((uint64_t)y & (RCL_SIMD_BITS(T) - 1))) \
    RCL_SIMD_BINARY(shr_##N, T, T, x >> ((uint64_t)y & (RCL_SIMD_BITS(T) - 1))) \
    RCL_SIMD_BINARY(saturating_add_##N, T, T, RCL_SIMD_SATURATE(T, 0)) \
    RCL_SIMD_BINARY(saturating_sub_##N, T, T, RCL_SIMD_SATURATE(T, 1)) \
    RCL_SIMD_UNARY(neg_##N, T, T, 0 - (uint64_t)x) \
    RCL_SIMD_UNARY(bswap_##N, T, T, rcl_simd_bswap((U)x, RCL_SIMD_BITS(T))) \
    RCL_SIMD_UNARY(bitreverse_##N, T, T, rcl_simd_bitreverse((U)x, RCL_SIMD_BITS(T))) \
    RCL_SIMD_UNARY(ctlz_##N, T, T, rcl_simd_ctlz((U)x, RCL_SIMD_BITS(T))) \
    RCL_SIMD_UNARY(cttz_##N, T, T, rcl_simd_cttz((U)x, RCL_SIMD_BITS(T))) \
    RCL_SIMD_UNARY(ctpop_##N, T, T, rcl_simd_ctpop((U)x, RCL_SIMD_BITS(T))) \
    RCL_SIMD_REDUCE(add_##N, T, (uint64_t)x + (uint64_t)y) \
    RCL_SIMD_REDUCE(mul_##N, T, (uint64_t)x * (uint64_t)y) \
    RCL_SIMD_REDUCE(and_##N, T, x & y) \
    RCL_SIMD_REDUCE(or_##N, T, x | y) \
    RCL_SIMD_REDUCE(xor_##N, T, x ^ y) \
    RCL_SIMD_REDUCE(min_##N, T, y < x ? y : x) \
    RCL_SIMD_REDUCE(max_##N, T, y > x ? y : x) \
    RCL_SIMD_REDUCE_ORDERED(add_ordered_##N, T, (uint64_t)x + (uint64_t)y) \
    RCL_SIMD_REDUCE_ORDERED(mul_ordered_##N, T, (uint64_t)x * (uint64_t)y) \
    /* The mask of a vector: the top bit of each element. */ \
    RCL_INLINE void rcl_simd_bitmask_##N(void *res, void *a, uintptr_t n, uintptr_t m) { \
        (void)m; \
        memset(res, 0, (n + 7) / 8); \
        for (uintptr_t i = 0; i < n; i++) \
            ((uint8_t *)res)[i / 8] |= (uint8_t)((((U)((T *)a)[i] >> (RCL_SIMD_BITS(T) - 1)) & 1) << (i % 8)); \
    } \
    RCL_INLINE void rcl_simd_reduce_any_##N(void *res, void *a, uintptr_t n, uintptr_t m) { \
        (void)m; \
        uint8_t any = 0; \
        for (uintptr_t i = 0; i < n; i++) any |= ((T *)a)[i] != 0; \
        *(uint8_t *)res = any; \
    } \
    RCL_INLINE void rcl_simd_reduce_all_##N(void *res, void *a, uintptr_t n, uintptr_t m) { \
        (void)m; \
        uint8_t all = 1; \
        for (uintptr_t i = 0; i < n; i++) all &= ((T *)a)[i] != 0; \
        *(uint8_t *)res = all; \
    } \
    RCL_SIMD_CASTS(N, T, x, x, x, x, x, x, x, x)
/* `F` completes the name of the C library's function for the float type: `sqrtf`, `sqrt`. */
#define RCL_SIMD_FLOAT(N, T, M, F) \
    RCL_SIMD_ANY(N, T, M) \
    RCL_SIMD_BINARY(add_##N, T, T, x + y) \
    RCL_SIMD_BINARY(sub_##N, T, T, x - y) \
    RCL_SIMD_BINARY(mul_##N, T, T, x * y) \
    RCL_SIMD_BINARY(div_##N, T, T, x / y) \
    RCL_SIMD_BINARY(rem_##N, T, T, fmod##F(x, y)) \
    RCL_SIMD_BINARY(minimum_number_##N, T, T, fmin##F(x, y)) \
    RCL_SIMD_BINARY(maximum_number_##N, T, T, fmax##F(x, y)) \
    RCL_SIMD_UNARY(neg_##N, T, T, -x) \
    RCL_SIMD_UNARY(fabs_##N, T, T, fabs##F(x)) \
    RCL_SIMD_UNARY(fsqrt_##N, T, T, sqrt##F(x)) \
    RCL_SIMD_UNARY(ceil_##N, T, T, ceil##F(x)) \
    RCL_SIMD_UNARY(floor_##N, T, T, floor##F(x)) \
    RCL_SIMD_UNARY(round_##N, T, T, round##F(x)) \
    RCL_SIMD_UNARY(trunc_##N, T, T, trunc##F(x)) \
    RCL_SIMD_UNARY(round_ties_even_##N, T, T, rint##F(x)) \
    RCL_SIMD_UNARY(fsin_##N, T, T, sin##F(x)) \
    RCL_SIMD_UNARY(fcos_##N, T, T, cos##F(x)) \
    RCL_SIMD_UNARY(fexp_##N, T, T, exp##F(x)) \
    RCL_SIMD_UNARY(fexp2_##N, T, T, exp2##F(x)) \
    RCL_SIMD_UNARY(flog_##N, T, T, log##F(x)) \
    RCL_SIMD_UNARY(flog2_##N, T, T, log2##F(x)) \
    RCL_SIMD_UNARY(flog10_##N, T, T, log10##F(x)) \
    RCL_SIMD_REDUCE(add_##N, T, x + y) \
    RCL_SIMD_REDUCE(mul_##N, T, x * y) \
    RCL_SIMD_REDUCE(min_##N, T, fmin##F(x, y)) \
    RCL_SIMD_REDUCE(max_##N, T, fmax##F(x, y)) \
    RCL_SIMD_REDUCE_ORDERED(add_ordered_##N, T, x + y) \
    RCL_SIMD_REDUCE_ORDERED(mul_ordered_##N, T, x * y) \
    RCL_INLINE void rcl_simd_fma_##N(void *res, void *a, void *b, void *c, uintptr_t n, uintptr_t m) { \
        (void)m; \
        for (uintptr_t i = 0; i < n; i++) ((T *)res)[i] = fma##F(((T *)a)[i], ((T *)b)[i], ((T *)c)[i]); \
    } \
    RCL_SIMD_CASTS(N, T, RCL_SIMD_FLOAT_TO_INT(int8_t), RCL_SIMD_FLOAT_TO_INT(int16_t), \
        RCL_SIMD_FLOAT_TO_INT(int32_t), RCL_SIMD_FLOAT_TO_INT(int64_t), RCL_SIMD_FLOAT_TO_INT(uint8_t), \
        RCL_SIMD_FLOAT_TO_INT(uint16_t), RCL_SIMD_FLOAT_TO_INT(uint32_t), RCL_SIMD_FLOAT_TO_INT(uint64_t))
/* The conversions of one element type to every element type; the eight expressions give the integers. */
#define RCL_SIMD_CASTS(N, T, I8, I16, I32, I64, U8, U16, U32, U64) \
    RCL_SIMD_UNARY(cast_##N##_i8, T, int8_t, I8) \
    RCL_SIMD_UNARY(cast_##N##_i16, T, int16_t, I16) \
    RCL_SIMD_UNARY(cast_##N##_i32, T, int32_t, I32) \
    RCL_SIMD_UNARY(cast_##N##_i64, T, int64_t, I64) \
    RCL_SIMD_UNARY(cast_##N##_u8, T, uint8_t, U8) \
    RCL_SIMD_UNARY(cast_##N##_u16, T, uint16_t, U16) \
    RCL_SIMD_UNARY(cast_##N##_u32, T, uint32_t, U32) \
    RCL_SIMD_UNARY(cast_##N##_u64, T, uint64_t, U64) \
    RCL_SIMD_UNARY(cast_##N##_f32, T, float, x) \
    RCL_SIMD_UNARY(cast_##N##_f64, T, double, x)
RCL_SIMD_INT(i8, int8_t, uint8_t, int8_t)
RCL_SIMD_INT(i16, int16_t, uint16_t, int16_t)
RCL_SIMD_INT(i32, int32_t, uint32_t, int32_t)
RCL_SIMD_INT(i64, int64_t, uint64_t, int64_t)
RCL_SIMD_INT(u8, uint8_t, uint8_t, int8_t)
RCL_SIMD_INT(u16, uint16_t, uint16_t, int16_t)
RCL_SIMD_INT(u32, uint32_t, uint32_t, int32_t)
RCL_SIMD_INT(u64, uint64_t, uint64_t, int64_t)
RCL_SIMD_FLOAT(f32, float, int32_t, f)
RCL_SIMD_FLOAT(f64, double, int64_t, )

/* The x86 instructions LLVM has intrinsics of its own for, under LLVM's names. A scalar form (`ss`, `sd`) works
   on the first element and copies the others from its first operand. */
RCL_INLINE void rcl_llvm_x86_sse_sfence(void) {}
RCL_INLINE void rcl_llvm_x86_sse2_lfence(void) {}
RCL_INLINE void rcl_llvm_x86_sse2_mfence(void) {}
/* A hint that memory will be read or written soon: nothing has to be done about it. */
static inline void rcl_llvm_prefetch_p0(const void *at, int32_t write, int32_t locality, int32_t kind) { (void)at; (void)write; (void)locality; (void)kind; }
/* The eight comparisons of `cmpps`; the last four are the first four negated, so they hold for a NaN. */
RCL_INLINE int rcl_x86_cmp(double x, double y, int predicate) {
    switch (predicate & 7) {
    case 0: return x == y;
    case 1: return x < y;
    case 2: return x <= y;
    case 3: return x != x || y != y;
    case 4: return !(x == y);
    case 5: return !(x < y);
    case 6: return !(x <= y);
    default: return x == x && y == y;
    }
}
/* A float as an integer the way the instructions convert it: what does not fit, and NaN, is the lowest integer. */
RCL_INLINE int32_t rcl_x86_i32(double x, int truncate) {
    double r = truncate ? trunc(x) : rint(x);
    return r >= -2147483648.0 && r < 2147483648.0 ? (int32_t)r : INT32_MIN;
}
RCL_INLINE int64_t rcl_x86_i64(double x, int truncate) {
    double r = truncate ? trunc(x) : rint(x);
    return r >= -9223372036854775808.0 && r < 9223372036854775808.0 ? (int64_t)r : INT64_MIN;
}
#define RCL_X86_UNARY(PACKED, SCALAR, T, EXPR) \
    RCL_INLINE void rcl_simd_x86_##PACKED(void *res, void *a, uintptr_t n, uintptr_t m) { \
        (void)m; \
        for (uintptr_t i = 0; i < n; i++) { T x = ((T *)a)[i]; ((T *)res)[i] = (T)(EXPR); } \
    } \
    RCL_INLINE void rcl_simd_x86_##SCALAR(void *res, void *a, uintptr_t n, uintptr_t m) { \
        (void)m; \
        T x = ((T *)a)[0]; \
        memcpy(res, a, n * sizeof(T)); \
        ((T *)res)[0] = (T)(EXPR); \
    }
#define RCL_X86_BINARY(PACKED, SCALAR, T, EXPR) \
    RCL_INLINE void rcl_simd_x86_##PACKED(void *res, void *a, void *b, uintptr_t n, uintptr_t m) { \
        (void)m; \
        for (uintptr_t i = 0; i < n; i++) { T x = ((T *)a)[i]; T y = ((T *)b)[i]; ((T *)res)[i] = (T)(EXPR); } \
    } \
    RCL_INLINE void rcl_simd_x86_##SCALAR(void *res, void *a, void *b, uintptr_t n, uintptr_t m) { \
        (void)m; \
        T x = ((T *)a)[0]; T y = ((T *)b)[0]; \
        memcpy(res, a, n * sizeof(T)); \
        ((T *)res)[0] = (T)(EXPR); \
    }
#define RCL_X86_ORDER(NAME, T, OP) \
    RCL_INLINE void rcl_simd_x86_##NAME(void *res, void *a, void *b, uintptr_t n, uintptr_t m) { \
        (void)n; (void)m; \
        *(int32_t *)res = ((T *)a)[0] OP ((T *)b)[0]; \
    }
#define RCL_X86_TO_INT(NAME, T, R, CONVERT, TRUNCATE) \
    RCL_INLINE void rcl_simd_x86_##NAME(void *res, void *a, uintptr_t n, uintptr_t m) { \
        (void)n; (void)m; \
        *(R *)res = CONVERT(((T *)a)[0], TRUNCATE); \
    }
/* `P` is the instruction set, `V` and `S` end the names of its packed and scalar forms, `M` is the integer a
   comparison fills. */
#define RCL_X86_FLOAT(P, V, S, T, M) \
    RCL_INLINE void rcl_simd_x86_##P##_cmp_##V(void *res, void *a, void *b, void *imm, uintptr_t n, uintptr_t m) { \
        (void)m; \
        for (uintptr_t i = 0; i < n; i++) \
            ((M *)res)[i] = -(M)rcl_x86_cmp(((T *)a)[i], ((T *)b)[i], *(int8_t *)imm); \
    } \
    RCL_INLINE void rcl_simd_x86_##P##_cmp_##S(void *res, void *a, void *b, void *imm, uintptr_t n, uintptr_t m) { \
        (void)m; \
        M first = -(M)rcl_x86_cmp(((T *)a)[0], ((T *)b)[0], *(int8_t *)imm); \
        memcpy(res, a, n * sizeof(T)); \
        ((M *)res)[0] = first; \
    } \
    /* Of a NaN and a number, both give their second operand. */ \
    RCL_X86_BINARY(P##_max_##V, P##_max_##S, T, x > y ? x : y) \
    RCL_X86_BINARY(P##_min_##V, P##_min_##S, T, x < y ? x : y) \
    RCL_X86_ORDER(P##_comieq_##S, T, ==) \
    RCL_X86_ORDER(P##_comilt_##S, T, <) \
    RCL_X86_ORDER(P##_comile_##S, T, <=) \
    RCL_X86_ORDER(P##_comigt_##S, T, >) \
    RCL_X86_ORDER(P##_comige_##S, T, >=) \
    RCL_X86_ORDER(P##_comineq_##S, T, !=) \
    RCL_X86_ORDER(P##_ucomieq_##S, T, ==) \
    RCL_X86_ORDER(P##_ucomilt_##S, T, <) \
    RCL_X86_ORDER(P##_ucomile_##S, T, <=) \
    RCL_X86_ORDER(P##_ucomigt_##S, T, >) \
    RCL_X86_ORDER(P##_ucomige_##S, T, >=) \
    RCL_X86_ORDER(P##_ucomineq_##S, T, !=) \
    RCL_X86_TO_INT(P##_cvt##S##2si, T, int32_t, rcl_x86_i32, 0) \
    RCL_X86_TO_INT(P##_cvtt##S##2si, T, int32_t, rcl_x86_i32, 1) \
    RCL_X86_TO_INT(P##_cvt##S##2si64, T, int64_t, rcl_x86_i64, 0) \
    RCL_X86_TO_INT(P##_cvtt##S##2si64, T, int64_t, rcl_x86_i64, 1)
RCL_X86_FLOAT(sse, ps, ss, float, int32_t)
RCL_X86_FLOAT(sse2, pd, sd, double, int64_t)
/* The instructions give approximations; these are the exact values. */
RCL_X86_UNARY(sse_rcp_ps, sse_rcp_ss, float, 1.0f / x)
RCL_X86_UNARY(sse_rsqrt_ps, sse_rsqrt_ss, float, 1.0f / sqrtf(x))
/* Floats to 32-bit integers; the two elements two doubles do not fill are zero. */
#define RCL_X86_TO_INTS(NAME, T, TRUNCATE) \
    RCL_INLINE void rcl_simd_x86_##NAME(void *res, void *a, uintptr_t n, uintptr_t m) { \
        for (uintptr_t i = 0; i < m; i++) ((int32_t *)res)[i] = i < n ? rcl_x86_i32(((T *)a)[i], TRUNCATE) : 0; \
    }
RCL_X86_TO_INTS(sse2_cvtps2dq, float, 0)
RCL_X86_TO_INTS(sse2_cvttps2dq, float, 1)
RCL_X86_TO_INTS(sse2_cvtpd2dq, double, 0)
RCL_X86_TO_INTS(sse2_cvttpd2dq, double, 1)
RCL_INLINE void rcl_simd_x86_sse2_cvtsd2ss(void *res, void *a, void *b, uintptr_t n, uintptr_t m) {
    (void)m;
    float first = (float)*(double *)b;
    memcpy(res, a, n * sizeof(float));
    *(float *)res = first;
}
/* Each element narrowed to half its width, held to the range of the narrow type: those of `a`, then those of `b`. */
#define RCL_X86_PACK(NAME, T, R, MIN, MAX) \
    RCL_INLINE void rcl_simd_x86_##NAME(void *res, void *a, void *b, uintptr_t n, uintptr_t m) { \
        (void)m; \
        for (uintptr_t i = 0; i < n; i++) { \
            T x = ((T *)a)[i]; T y = ((T *)b)[i]; \
            ((R *)res)[i] = (R)(x < MIN ? MIN : x > MAX ? MAX : x); \
            ((R *)res)[n + i] = (R)(y < MIN ? MIN : y > MAX ? MAX : y); \
        } \
    }
RCL_X86_PACK(sse2_packsswb_128, int16_t, int8_t, -128, 127)
RCL_X86_PACK(sse2_packssdw_128, int32_t, int16_t, -32768, 32767)
RCL_X86_PACK(sse2_packuswb_128, int16_t, uint8_t, 0, 255)
/* The instructions that crates lean on most are the processor's own on x86-64: a crate asks the processor (`cpuid`,
   below) before it uses one that not every x86-64 has. Each is written as its bytes, with its operands in set
   registers, so that gcc takes it without being told of the instruction set and tcc, whose assembler knows few
   vector instructions, takes it as well. RCL_PLAIN_C keeps the C that other processors get. */
#if defined(__x86_64__) && !defined(RCL_PLAIN_C)
#define RCL_X86_INSTRUCTIONS 1
/* tcc keeps no value in a vector register from one statement to the next, and names none as changed. */
#if defined(__TINYC__)
#define RCL_X86_CHANGED "memory"
#else
#define RCL_X86_CHANGED "memory", "xmm0", "xmm1", "xmm2"
#endif
/* `res` = the instruction of the 16 bytes at `a` (in xmm0, where the answer is left) and at `b` (in xmm1). */
#define RCL_X86_PAIR(INSTRUCTION, res, a, b) \
    __asm__ volatile(".byte 0xf3,0x0f,0x6f,0x06\n" /* movdqu (%rsi), %xmm0 */ \
                     ".byte 0xf3,0x0f,0x6f,0x0a\n" /* movdqu (%rdx), %xmm1 */ \
                     ".byte " INSTRUCTION "\n" \
                     ".byte 0xf3,0x0f,0x7f,0x07\n" /* movdqu %xmm0, (%rdi) */ \
                     : : "D"((void *)(res)), "S"((void *)(a)), "d"((void *)(b)) : RCL_X86_CHANGED)
/* An instruction that works on each 16 bytes by themselves, over vectors of BYTES bytes. */
#define RCL_X86_LANES(NAME, BYTES, INSTRUCTION) \
    RCL_INLINE void rcl_simd_x86_##NAME(void *res, void *a, void *b, uintptr_t n, uintptr_t m) { \
        (void)n; (void)m; \
        for (uintptr_t at = 0; at < (BYTES); at += 16) \
            RCL_X86_PAIR(INSTRUCTION, (uint8_t *)res + at, (uint8_t *)a + at, (uint8_t *)b + at); \
    }
RCL_X86_LANES(sse2_pmadd_wd, 4 * m, "0x66,0x0f,0xf5,0xc1")
RCL_X86_LANES(sse2_psad_bw, 8 * m, "0x66,0x0f,0xf6,0xc1")
RCL_X86_LANES(ssse3_pshuf_b_128, n, "0x66,0x0f,0x38,0x00,0xc1")
RCL_X86_LANES(ssse3_pmadd_ub_sw_128, 2 * m, "0x66,0x0f,0x38,0x04,0xc1")
RCL_X86_LANES(aesni_aesenc, 16, "0x66,0x0f,0x38,0xdc,0xc1")
RCL_X86_LANES(aesni_aesenclast, 16, "0x66,0x0f,0x38,0xdd,0xc1")
RCL_X86_LANES(aesni_aesdec, 16, "0x66,0x0f,0x38,0xde,0xc1")
RCL_X86_LANES(aesni_aesdeclast, 16, "0x66,0x0f,0x38,0xdf,0xc1")
RCL_X86_LANES(sha256msg1, 16, "0x0f,0x38,0xcc,0xc1")
RCL_X86_LANES(sha256msg2, 16, "0x0f,0x38,0xcd,0xc1")
RCL_INLINE void rcl_simd_x86_aesni_aesimc(void *res, void *a, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    RCL_X86_PAIR("0x66,0x0f,0x38,0xdb,0xc1", res, a, a);
}
/* The immediate, which picks the half of each operand, is part of the instruction: one of four. */
RCL_INLINE void rcl_simd_x86_pclmulqdq(void *res, void *a, void *b, void *imm, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    uint8_t which = *(uint8_t *)imm;
    if (which & 16) {
        if (which & 1) RCL_X86_PAIR("0x66,0x0f,0x3a,0x44,0xc1,0x11", res, a, b);
        else RCL_X86_PAIR("0x66,0x0f,0x3a,0x44,0xc1,0x10", res, a, b);
    } else {
        if (which & 1) RCL_X86_PAIR("0x66,0x0f,0x3a,0x44,0xc1,0x01", res, a, b);
        else RCL_X86_PAIR("0x66,0x0f,0x3a,0x44,0xc1,0x00", res, a, b);
    }
}
/* Two rounds of SHA-256: the state in xmm1 and xmm2, the words and constants in xmm0. */
RCL_INLINE void rcl_simd_x86_sha256rnds2(void *res, void *a, void *b, void *k, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    __asm__ volatile(".byte 0xf3,0x0f,0x6f,0x0e\n" /* movdqu (%rsi), %xmm1 */
                     ".byte 0xf3,0x0f,0x6f,0x12\n" /* movdqu (%rdx), %xmm2 */
                     ".byte 0xf3,0x0f,0x6f,0x01\n" /* movdqu (%rcx), %xmm0 */
                     ".byte 0x0f,0x38,0xcb,0xca\n" /* sha256rnds2 %xmm2, %xmm1 */
                     ".byte 0xf3,0x0f,0x7f,0x0f\n" /* movdqu %xmm1, (%rdi) */
                     : : "D"(res), "S"(a), "d"(b), "c"(k) : RCL_X86_CHANGED);
}
/* CRC-32C of a value after `crc`: the sum in rax, the value in rcx. */
#define RCL_X86_CRC(NAME, SUM, T, INSTRUCTION) \
    RCL_INLINE void rcl_simd_x86_sse42_##NAME(void *res, void *crc, void *v, uintptr_t n, uintptr_t m) { \
        (void)n; (void)m; \
        uint64_t sum = *(SUM *)crc, value = *(T *)v; \
        __asm__(".byte " INSTRUCTION : "+a"(sum) : "c"(value)); \
        *(SUM *)res = (SUM)sum; \
    }
RCL_X86_CRC(crc32_32_8, uint32_t, uint8_t, "0xf2,0x0f,0x38,0xf0,0xc1")
RCL_X86_CRC(crc32_32_16, uint32_t, uint16_t, "0x66,0xf2,0x0f,0x38,0xf1,0xc1")
RCL_X86_CRC(crc32_32_32, uint32_t, uint32_t, "0xf2,0x0f,0x38,0xf1,0xc1")
RCL_X86_CRC(crc32_64_64, uint64_t, uint64_t, "0xf2,0x48,0x0f,0x38,0xf1,0xc1")
#endif
#if !defined(RCL_X86_INSTRUCTIONS)
RCL_INLINE void rcl_simd_x86_sse2_pmadd_wd(void *res, void *a, void *b, uintptr_t n, uintptr_t m) {
    (void)n;
    int16_t *x = (int16_t *)a, *y = (int16_t *)b;
    for (uintptr_t i = 0; i < m; i++)
        ((int32_t *)res)[i] = (int32_t)((uint32_t)(x[2 * i] * y[2 * i]) + (uint32_t)(x[2 * i + 1] * y[2 * i + 1]));
}
RCL_INLINE void rcl_simd_x86_sse2_psad_bw(void *res, void *a, void *b, uintptr_t n, uintptr_t m) {
    (void)n;
    uint8_t *x = (uint8_t *)a, *y = (uint8_t *)b;
    for (uintptr_t i = 0; i < m; i++) {
        uint64_t sum = 0;
        for (uintptr_t j = 8 * i; j < 8 * i + 8; j++) sum += x[j] > y[j] ? x[j] - y[j] : y[j] - x[j];
        ((uint64_t *)res)[i] = sum;
    }
}
#endif
/* Every element shifted by one count, the low 64 bits of the second operand; a count of the element's width or
   more shifts every bit out. */
#define RCL_X86_SHIFT(NAME, T, EXPR) \
    RCL_INLINE void rcl_simd_x86_##NAME(void *res, void *a, void *count, uintptr_t n, uintptr_t m) { \
        (void)m; \
        uint64_t c = *(uint64_t *)count; \
        uint64_t bits = RCL_SIMD_BITS(T); \
        for (uintptr_t i = 0; i < n; i++) { T x = ((T *)a)[i]; ((T *)res)[i] = (T)(EXPR); } \
    }
RCL_X86_SHIFT(sse2_psll_w, uint16_t, c >= bits ? 0 : (uint64_t)x << c)
RCL_X86_SHIFT(sse2_psll_d, uint32_t, c >= bits ? 0 : (uint64_t)x << c)
RCL_X86_SHIFT(sse2_psll_q, uint64_t, c >= bits ? 0 : (uint64_t)x << c)
RCL_X86_SHIFT(sse2_psrl_w, uint16_t, c >= bits ? 0 : (uint64_t)x >> c)
RCL_X86_SHIFT(sse2_psrl_d, uint32_t, c >= bits ? 0 : (uint64_t)x >> c)
RCL_X86_SHIFT(sse2_psrl_q, uint64_t, c >= bits ? 0 : (uint64_t)x >> c)
RCL_X86_SHIFT(sse2_psra_w, int16_t, x >> (c >= bits ? bits - 1 : c))
RCL_X86_SHIFT(sse2_psra_d, int32_t, x >> (c >= bits ? bits - 1 : c))

/* The x86 instructions past SSE2 that crates reach once the processor says it has them. Each is written out in
   C, so that any C compiler takes it; the processor's own instruction is used for the ones above alone. */
#if !defined(RCL_X86_INSTRUCTIONS)
/* Bytes picked by index within each 16 bytes; an index with its top bit set gives zero. */
RCL_INLINE void rcl_simd_x86_ssse3_pshuf_b_128(void *res, void *a, void *b, uintptr_t n, uintptr_t m) {
    (void)m;
    uint8_t *x = (uint8_t *)a, *y = (uint8_t *)b;
    for (uintptr_t i = 0; i < n; i++)
        ((uint8_t *)res)[i] = (y[i] & 0x80) ? 0 : x[(i & ~(uintptr_t)15) | (y[i] & 15)];
}
#endif
#define rcl_simd_x86_avx2_pshuf_b rcl_simd_x86_ssse3_pshuf_b_128
/* Elements picked by index from the whole vector. */
RCL_INLINE void rcl_simd_x86_avx2_permd(void *res, void *a, void *b, uintptr_t n, uintptr_t m) {
    (void)m;
    for (uintptr_t i = 0; i < n; i++) ((uint32_t *)res)[i] = ((uint32_t *)a)[((uint32_t *)b)[i] & (n - 1)];
}
#define rcl_simd_x86_avx2_permps rcl_simd_x86_avx2_permd
#define rcl_simd_x86_avx2_pmadd_wd rcl_simd_x86_sse2_pmadd_wd
#define rcl_simd_x86_avx2_psad_bw rcl_simd_x86_sse2_psad_bw
#if !defined(RCL_X86_INSTRUCTIONS)
/* Unsigned bytes times signed bytes, each two neighbours added and held to 16 bits. */
RCL_INLINE void rcl_simd_x86_ssse3_pmadd_ub_sw_128(void *res, void *a, void *b, uintptr_t n, uintptr_t m) {
    (void)n;
    uint8_t *x = (uint8_t *)a;
    int8_t *y = (int8_t *)b;
    for (uintptr_t i = 0; i < m; i++) {
        int32_t sum = x[2 * i] * y[2 * i] + x[2 * i + 1] * y[2 * i + 1];
        ((int16_t *)res)[i] = (int16_t)(sum < -32768 ? -32768 : sum > 32767 ? 32767 : sum);
    }
}
#endif
#define rcl_simd_x86_avx2_pmadd_ub_sw rcl_simd_x86_ssse3_pmadd_ub_sw_128
/* Every element shifted by the count in the same element of the second operand. */
#define RCL_X86_SHIFTS(NAME, T, U, EXPR) \
    RCL_INLINE void rcl_simd_x86_##NAME(void *res, void *a, void *count, uintptr_t n, uintptr_t m) { \
        (void)m; \
        uint64_t bits = RCL_SIMD_BITS(T); \
        for (uintptr_t i = 0; i < n; i++) { \
            T x = ((T *)a)[i]; uint64_t c = ((U *)count)[i]; \
            ((T *)res)[i] = (T)(EXPR); \
        } \
    }
RCL_X86_SHIFTS(avx2_psllv_d, uint32_t, uint32_t, c >= bits ? 0 : (uint64_t)x << c)
RCL_X86_SHIFTS(avx2_psllv_q, uint64_t, uint64_t, c >= bits ? 0 : (uint64_t)x << c)
RCL_X86_SHIFTS(avx2_psrlv_d, uint32_t, uint32_t, c >= bits ? 0 : (uint64_t)x >> c)
RCL_X86_SHIFTS(avx2_psrlv_q, uint64_t, uint64_t, c >= bits ? 0 : (uint64_t)x >> c)
RCL_X86_SHIFTS(avx2_psrav_d, int32_t, uint32_t, x >> (c >= bits ? bits - 1 : c))
#define rcl_simd_x86_avx2_psllv_d_256 rcl_simd_x86_avx2_psllv_d
#define rcl_simd_x86_avx2_psllv_q_256 rcl_simd_x86_avx2_psllv_q
#define rcl_simd_x86_avx2_psrlv_d_256 rcl_simd_x86_avx2_psrlv_d
#define rcl_simd_x86_avx2_psrlv_q_256 rcl_simd_x86_avx2_psrlv_q
#define rcl_simd_x86_avx2_psrav_d_256 rcl_simd_x86_avx2_psrav_d
/* A vector read from memory at any alignment: the operand is the pointer. */
RCL_INLINE void rcl_simd_x86_sse3_ldu_dq(void *res, void *a, uintptr_t n, uintptr_t m) {
    (void)n;
    memcpy(res, *(void **)a, m);
}
#define rcl_simd_x86_avx_ldu_dq_256 rcl_simd_x86_sse3_ldu_dq
/* Elements read from memory at `base + offset * scale`, each where the top bit of its mask element is set; the
   others come from `src`. */
#define RCL_X86_GATHER(NAME, OFFSET, T) \
    RCL_INLINE void rcl_simd_x86_##NAME(void *res, void *src, void *base, void *offsets, void *mask, void *scale, uintptr_t n, uintptr_t m) { \
        (void)n; \
        char *from = *(char **)base; \
        int64_t by = *(int8_t *)scale; \
        for (uintptr_t i = 0; i < m; i++) { \
            if (((T *)mask)[i] < 0) memcpy((T *)res + i, from + (int64_t)((OFFSET *)offsets)[i] * by, sizeof(T)); \
            else ((T *)res)[i] = ((T *)src)[i]; \
        } \
    }
RCL_X86_GATHER(avx2_gather_d_d, int32_t, int32_t)
RCL_X86_GATHER(avx2_gather_d_q, int32_t, int64_t)
RCL_X86_GATHER(avx2_gather_q_q, int64_t, int64_t)
RCL_X86_GATHER(avx2_gather_q_d_256, int64_t, int32_t)
#define rcl_simd_x86_avx2_gather_d_d_256 rcl_simd_x86_avx2_gather_d_d
#define rcl_simd_x86_avx2_gather_d_q_256 rcl_simd_x86_avx2_gather_d_q
#define rcl_simd_x86_avx2_gather_q_q_256 rcl_simd_x86_avx2_gather_q_q
#define rcl_simd_x86_avx2_gather_d_ps rcl_simd_x86_avx2_gather_d_d
#define rcl_simd_x86_avx2_gather_d_ps_256 rcl_simd_x86_avx2_gather_d_d
#define rcl_simd_x86_avx2_gather_d_pd rcl_simd_x86_avx2_gather_d_q
#define rcl_simd_x86_avx2_gather_d_pd_256 rcl_simd_x86_avx2_gather_d_q
#define rcl_simd_x86_avx2_gather_q_pd rcl_simd_x86_avx2_gather_q_q
#define rcl_simd_x86_avx2_gather_q_pd_256 rcl_simd_x86_avx2_gather_q_q
#define rcl_simd_x86_avx2_gather_q_ps_256 rcl_simd_x86_avx2_gather_q_d_256
#if !defined(RCL_X86_INSTRUCTIONS)
/* CRC-32C of `bytes` bytes of `v` after `crc`. */
static inline uint32_t rcl_x86_crc32c(uint32_t crc, uint64_t v, int bytes) {
    for (int byte = 0; byte < bytes; byte++) {
        crc ^= (uint8_t)(v >> (8 * byte));
        for (int bit = 0; bit < 8; bit++) crc = (crc >> 1) ^ (0x82F63B78u & (0u - (crc & 1)));
    }
    return crc;
}
RCL_INLINE void rcl_simd_x86_sse42_crc32_32_8(void *res, void *crc, void *v, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    *(uint32_t *)res = rcl_x86_crc32c(*(uint32_t *)crc, *(uint8_t *)v, 1);
}
RCL_INLINE void rcl_simd_x86_sse42_crc32_32_16(void *res, void *crc, void *v, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    *(uint32_t *)res = rcl_x86_crc32c(*(uint32_t *)crc, *(uint16_t *)v, 2);
}
RCL_INLINE void rcl_simd_x86_sse42_crc32_32_32(void *res, void *crc, void *v, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    *(uint32_t *)res = rcl_x86_crc32c(*(uint32_t *)crc, *(uint32_t *)v, 4);
}
RCL_INLINE void rcl_simd_x86_sse42_crc32_64_64(void *res, void *crc, void *v, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    *(uint64_t *)res = rcl_x86_crc32c((uint32_t)*(uint64_t *)crc, *(uint64_t *)v, 8);
}
#endif
/* The bits of `a` that `mask` picks, packed at the low end, and the opposite: the low bits of `a` spread to where
   `mask` has bits. */
static inline uint64_t rcl_x86_pext(uint64_t a, uint64_t mask) {
    uint64_t out = 0;
    for (uint64_t bit = 1; mask; mask &= mask - 1, bit <<= 1)
        if (a & mask & (0 - mask)) out |= bit;
    return out;
}
static inline uint64_t rcl_x86_pdep(uint64_t a, uint64_t mask) {
    uint64_t out = 0;
    for (uint64_t bit = 1; mask; mask &= mask - 1, bit <<= 1)
        if (a & bit) out |= mask & (0 - mask);
    return out;
}
#define RCL_X86_BITS(NAME, T, FUNCTION) \
    RCL_INLINE void rcl_simd_x86_##NAME(void *res, void *a, void *mask, uintptr_t n, uintptr_t m) { \
        (void)n; (void)m; \
        *(T *)res = (T)FUNCTION(*(T *)a, *(T *)mask); \
    }
RCL_X86_BITS(bmi_pext_32, uint32_t, rcl_x86_pext)
RCL_X86_BITS(bmi_pext_64, uint64_t, rcl_x86_pext)
RCL_X86_BITS(bmi_pdep_32, uint32_t, rcl_x86_pdep)
RCL_X86_BITS(bmi_pdep_64, uint64_t, rcl_x86_pdep)
#if !defined(RCL_X86_INSTRUCTIONS)
/* The product of two 64-bit polynomials over the field of two elements: the immediate picks the half of each
   operand. */
RCL_INLINE void rcl_simd_x86_pclmulqdq(void *res, void *a, void *b, void *imm, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    uint8_t which = *(uint8_t *)imm;
    uint64_t x = ((uint64_t *)a)[which & 1], y = ((uint64_t *)b)[(which >> 4) & 1], low = 0, high = 0;
    for (int i = 0; i < 64; i++) {
        uint64_t take = 0 - ((y >> i) & 1);
        low ^= (x << i) & take;
        high ^= (i ? x >> (64 - i) : 0) & take;
    }
    ((uint64_t *)res)[0] = low;
    ((uint64_t *)res)[1] = high;
}
#endif
/* AES. The two tables, a byte's substitute and what it is the substitute of, are worked out on first use. Two
   threads that both work them out write the same bytes. */
static uint8_t rcl_aes_box[2][256];
static int rcl_aes_boxed;
static inline void rcl_aes_boxes(void) {
    if (rcl_aes_boxed) return;
    uint8_t p = 1, q = 1;
    do {
        p = (uint8_t)(p ^ (p << 1) ^ ((p & 0x80) ? 0x1b : 0));
        q ^= (uint8_t)(q << 1);
        q ^= (uint8_t)(q << 2);
        q ^= (uint8_t)(q << 4);
        q ^= (q & 0x80) ? 0x09 : 0;
        uint8_t x = (uint8_t)(q ^ (q << 1 | q >> 7) ^ (q << 2 | q >> 6) ^ (q << 3 | q >> 5) ^ (q << 4 | q >> 4) ^ 0x63);
        rcl_aes_box[0][p] = x;
        rcl_aes_box[1][x] = p;
    } while (p != 1);
    rcl_aes_box[0][0] = 0x63;
    rcl_aes_box[1][0x63] = 0;
    rcl_aes_boxed = 1;
}
static inline uint8_t rcl_aes_twice(uint8_t x) { return (uint8_t)((x << 1) ^ ((x >> 7) * 0x1b)); }
/* The columns of a state mixed, each as the decryption mixes it. */
static inline void rcl_aes_unmix(uint8_t *state) {
    for (int column = 0; column < 4; column++) {
        uint8_t *c = state + 4 * column, out[4];
        for (int row = 0; row < 4; row++) {
            uint8_t sum = 0;
            /* The factors 14, 11, 13 and 9, from this row on. */
            static const uint8_t factors[4] = {14, 11, 13, 9};
            for (int k = 0; k < 4; k++) {
                uint8_t x = c[(row + k) & 3], x2 = rcl_aes_twice(x), x4 = rcl_aes_twice(x2), x8 = rcl_aes_twice(x4);
                uint8_t f = factors[k];
                sum ^= (uint8_t)(((f & 1) ? x : 0) ^ ((f & 2) ? x2 : 0) ^ ((f & 4) ? x4 : 0) ^ x8);
            }
            out[row] = sum;
        }
        memcpy(c, out, 4);
    }
}
/* One round of the cipher on each 16 bytes of `a`: `inverse` is the decryption's round, and the last round of
   either mixes no columns. */
static inline void rcl_aes_round(void *res, void *a, void *key, int inverse, int mix) {
    rcl_aes_boxes();
    uint8_t *in = (uint8_t *)a, state[16];
    for (int i = 0; i < 16; i++) {
        int row = i & 3, column = i >> 2;
        int from = row + 4 * ((inverse ? column + 4 - row : column + row) & 3);
        state[i] = rcl_aes_box[inverse][in[from]];
    }
    if (mix && inverse) rcl_aes_unmix(state);
    if (mix && !inverse) {
        for (int column = 0; column < 4; column++) {
            uint8_t *c = state + 4 * column, a0 = c[0], a1 = c[1], a2 = c[2], a3 = c[3], all = a0 ^ a1 ^ a2 ^ a3;
            c[0] = a0 ^ all ^ rcl_aes_twice(a0 ^ a1);
            c[1] = a1 ^ all ^ rcl_aes_twice(a1 ^ a2);
            c[2] = a2 ^ all ^ rcl_aes_twice(a2 ^ a3);
            c[3] = a3 ^ all ^ rcl_aes_twice(a3 ^ a0);
        }
    }
    for (int i = 0; i < 16; i++) ((uint8_t *)res)[i] = state[i] ^ ((uint8_t *)key)[i];
}
#if !defined(RCL_X86_INSTRUCTIONS)
#define RCL_X86_AES(NAME, INVERSE, MIX) \
    RCL_INLINE void rcl_simd_x86_aesni_##NAME(void *res, void *a, void *key, uintptr_t n, uintptr_t m) { \
        (void)n; (void)m; \
        rcl_aes_round(res, a, key, INVERSE, MIX); \
    }
RCL_X86_AES(aesenc, 0, 1)
RCL_X86_AES(aesenclast, 0, 0)
RCL_X86_AES(aesdec, 1, 1)
RCL_X86_AES(aesdeclast, 1, 0)
RCL_INLINE void rcl_simd_x86_aesni_aesimc(void *res, void *a, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    memcpy(res, a, 16);
    rcl_aes_unmix((uint8_t *)res);
}
#endif
RCL_INLINE void rcl_simd_x86_aesni_aeskeygenassist(void *res, void *a, void *imm, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    rcl_aes_boxes();
    uint32_t round = *(uint8_t *)imm;
    for (int half = 0; half < 2; half++) {
        uint8_t *w = (uint8_t *)a + 8 * half + 4;
        uint32_t sub = (uint32_t)rcl_aes_box[0][w[0]] | (uint32_t)rcl_aes_box[0][w[1]] << 8
            | (uint32_t)rcl_aes_box[0][w[2]] << 16 | (uint32_t)rcl_aes_box[0][w[3]] << 24;
        uint32_t turned = ((sub >> 8) | (sub << 24)) ^ round;
        memcpy((uint8_t *)res + 8 * half, &sub, 4);
        memcpy((uint8_t *)res + 8 * half + 4, &turned, 4);
    }
}
/* SHA-1 and SHA-256, as the processor's instructions for them are defined. */
static inline uint32_t rcl_x86_rol(uint32_t x, int by) { return (x << by) | (x >> (32 - by)); }
RCL_INLINE void rcl_simd_x86_sha1rnds4(void *res, void *a, void *b, void *imm, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    static const uint32_t constants[4] = {0x5A827999u, 0x6ED9EBA1u, 0x8F1BBCDCu, 0xCA62C1D6u};
    uint32_t *state = (uint32_t *)a, *words = (uint32_t *)b;
    int kind = *(uint8_t *)imm & 3;
    uint32_t A = state[3], B = state[2], C = state[1], D = state[0], E = 0;
    for (int i = 0; i < 4; i++) {
        uint32_t f = kind == 0 ? (B & C) ^ (~B & D) : kind == 2 ? (B & C) ^ (B & D) ^ (C & D) : B ^ C ^ D;
        uint32_t next = f + rcl_x86_rol(A, 5) + words[3 - i] + E + constants[kind];
        E = D; D = C; C = rcl_x86_rol(B, 30); B = A; A = next;
    }
    uint32_t out[4] = {D, C, B, A};
    memcpy(res, out, 16);
}
RCL_INLINE void rcl_simd_x86_sha1nexte(void *res, void *a, void *b, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    uint32_t out[4];
    memcpy(out, b, 16);
    out[3] += rcl_x86_rol(((uint32_t *)a)[3], 30);
    memcpy(res, out, 16);
}
RCL_INLINE void rcl_simd_x86_sha1msg1(void *res, void *a, void *b, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    uint32_t *x = (uint32_t *)a, *y = (uint32_t *)b;
    uint32_t out[4] = {y[2] ^ x[0], y[3] ^ x[1], x[0] ^ x[2], x[1] ^ x[3]};
    memcpy(res, out, 16);
}
RCL_INLINE void rcl_simd_x86_sha1msg2(void *res, void *a, void *b, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    uint32_t *x = (uint32_t *)a, *y = (uint32_t *)b, out[4];
    out[3] = rcl_x86_rol(x[3] ^ y[2], 1);
    out[2] = rcl_x86_rol(x[2] ^ y[1], 1);
    out[1] = rcl_x86_rol(x[1] ^ y[0], 1);
    out[0] = rcl_x86_rol(x[0] ^ out[3], 1);
    memcpy(res, out, 16);
}
static inline uint32_t rcl_x86_ror(uint32_t x, int by) { return (x >> by) | (x << (32 - by)); }
#if !defined(RCL_X86_INSTRUCTIONS)
RCL_INLINE void rcl_simd_x86_sha256rnds2(void *res, void *a, void *b, void *k, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    uint32_t *s1 = (uint32_t *)a, *s2 = (uint32_t *)b, *wk = (uint32_t *)k;
    uint32_t A = s2[3], B = s2[2], C = s1[3], D = s1[2], E = s2[1], F = s2[0], G = s1[1], H = s1[0];
    for (int i = 0; i < 2; i++) {
        uint32_t t1 = H + (rcl_x86_ror(E, 6) ^ rcl_x86_ror(E, 11) ^ rcl_x86_ror(E, 25)) + ((E & F) ^ (~E & G)) + wk[i];
        uint32_t t2 = (rcl_x86_ror(A, 2) ^ rcl_x86_ror(A, 13) ^ rcl_x86_ror(A, 22)) + ((A & B) ^ (A & C) ^ (B & C));
        H = G; G = F; F = E; E = D + t1; D = C; C = B; B = A; A = t1 + t2;
    }
    uint32_t out[4] = {F, E, B, A};
    memcpy(res, out, 16);
}
RCL_INLINE void rcl_simd_x86_sha256msg1(void *res, void *a, void *b, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    uint32_t *x = (uint32_t *)a, out[4];
    for (int i = 0; i < 4; i++) {
        uint32_t next = i < 3 ? x[i + 1] : ((uint32_t *)b)[0];
        out[i] = x[i] + (rcl_x86_ror(next, 7) ^ rcl_x86_ror(next, 18) ^ (next >> 3));
    }
    memcpy(res, out, 16);
}
RCL_INLINE void rcl_simd_x86_sha256msg2(void *res, void *a, void *b, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    uint32_t *x = (uint32_t *)a, *y = (uint32_t *)b, out[4];
    for (int i = 0; i < 4; i++) {
        uint32_t before = i < 2 ? y[i + 2] : out[i - 2];
        out[i] = x[i] + (rcl_x86_ror(before, 17) ^ rcl_x86_ror(before, 19) ^ (before >> 10));
    }
    memcpy(res, out, 16);
}
#endif
#if defined(__x86_64__)
/* The instructions `cpuid` and `xgetbv`: what the processor says of itself, less the instructions this header has
   no function for. A crate that asks before it uses one of those then takes its other code: nothing of AVX-512
   and of what goes with it, no random numbers of the processor's, no half-width floats, no SSE4a. The SHA
   instructions it has functions for and still does not say: a hash by them is vectors shuffled between each two,
   which here are loops over their elements, and the tests of a program that hashes its files ran in half the
   time on the hash's plain code. A null place is a register nobody reads. */
static inline void rcl_asm_cpuid(uint32_t leaf, uint32_t sub, void *a, void *b, void *c, void *d)
{
    uint32_t ax = leaf, bx = 0, cx = sub, dx = 0;
    __asm__("cpuid" : "=a"(ax), "=b"(bx), "=c"(cx), "=d"(dx) : "0"(ax), "2"(cx));
    if (leaf == 1) cx &= ~(((uint32_t)1 << 29) | ((uint32_t)1 << 30));
    if (leaf == 7 && sub == 0) { bx &= 0x01880329u; cx = 0; dx = 0; }
    if (leaf == 7 && sub != 0) { ax = 0; bx = 0; cx = 0; dx = 0; }
    if (leaf == 0x80000001u) cx &= ~((uint32_t)1 << 6);
    if (a) memcpy(a, &ax, 4);
    if (b) memcpy(b, &bx, 4);
    if (c) memcpy(c, &cx, 4);
    if (d) memcpy(d, &dx, 4);
}
static inline void rcl_asm_xgetbv(uint32_t index, void *a, void *d)
{
    uint32_t ax = 0, dx = 0;
    __asm__(".byte 0x0f, 0x01, 0xd0" : "=a"(ax), "=d"(dx) : "c"(index));
    if (a) memcpy(a, &ax, 4);
    if (d) memcpy(d, &dx, 4);
}
RCL_INLINE void rcl_simd_x86_xgetbv(void *res, void *index, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    uint32_t half[2];
    rcl_asm_xgetbv(*(uint32_t *)index, &half[0], &half[1]);
    memcpy(res, half, 8);
}
/* The processor's count of cycles. */
RCL_INLINE void rcl_simd_x86_rdtsc(void *res, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    uint32_t ax = 0, dx = 0;
    __asm__ volatile(".byte 0x0f, 0x31" : "=a"(ax), "=d"(dx));
    *(uint64_t *)res = (uint64_t)dx << 32 | ax;
}
/* The count, and after it the number the system gave the processor. */
RCL_INLINE void rcl_simd_x86_rdtscp(void *res, uintptr_t n, uintptr_t m) {
    (void)n; (void)m;
    uint32_t ax = 0, dx = 0, cx = 0;
    __asm__ volatile(".byte 0x0f, 0x01, 0xf9" : "=a"(ax), "=d"(dx), "=c"(cx));
    uint64_t count = (uint64_t)dx << 32 | ax;
    memcpy(res, &count, 8);
    memcpy((char *)res + 8, &cx, 4);
}
#endif

static const float inff = 1.0 / 0.0;
static const double inf = 1.0 / 0.0;
/* A float from its bits. A NaN constant is written this way: `NAN` or `0.0 / 0.0` gives whichever NaN the
   compiler or the processor makes, and Rust's constant has one sign and one payload. */
static inline float rcl_f32_from_bits(uint32_t bits){float val; memcpy(&val, &bits, sizeof(val)); return val;}
static inline double rcl_f64_from_bits(uint64_t bits){double val; memcpy(&val, &bits, sizeof(val)); return val;}
int fcntl(int fd, int op, ...);
long syscall(long number, ...);
#ifndef __SDCC
static inline uint8_t **get_environ()
{
    extern char **environ;
    return (uint8_t **)environ;
}
/* Where the C library keeps the environment: a program that stores there changes what `execvp` and `getenv` see. */
static inline uint8_t ***rcl_environ_place(void)
{
    extern char **environ;
    return (uint8_t ***)&environ;
}
#endif
union System_MidpointRounding{int32_t inner;};
#ifndef NO_FLOAT
double round(double);
static inline double System_Math_Roundf6414System_Runtime23System_MidpointRoundingf64(double val,union System_MidpointRounding rounding){
	return round(val);
}
float roundf(float);
static inline float System_MathF_Roundf3214System_Runtime23System_MidpointRoundingf32(float val,union System_MidpointRounding rounding){
	return roundf(val);
}
#endif
int ioctl(int fd, unsigned long op, ...);
int pthread_attr_init(void* attr);
int pthread_attr_destroy(void* attr);
int poll(void *fds, uint64_t nfds, int timeout);
int pthread_getattr_np(uint64_t thread, void *attr);
int pthread_attr_getstack(void *attr,
                          void *stackaddr, size_t *stacksize);
int sched_getaffinity(int32_t pid, size_t cpusetsize,
                      void *mask);
int sigemptyset(void *set);
int sigaction(int sig, void* act,
       void* oact); 
int sigaltstack(void *new_ss, void* old_ss);
union System_Exception {void* data_pointer;};
#if defined(RCL_UNIT) && !defined(MAIN_FILE)
extern union System_Exception global_uwnind_exception;
#else
union System_Exception global_uwnind_exception;
#endif
#define RUST_THROW(arg) arg; abort();
#define RUST_CATCH if(true){
#define RUST_RETHROW abort();
/* Unwinding. A panic does not jump. It leaves the exception it carries in a slot of its thread and returns, and
   every function a panic can pass through looks at the slot after each call: it runs its cleanup and returns in
   its turn, until a catch_unwind takes the exception out. What a function returns on that way is never read. */
#if defined(RCL_UNIT) && !defined(MAIN_FILE)
extern _Thread_local void *rcl_unwinding_exception;
#else
_Thread_local void *rcl_unwinding_exception;
#endif
/* The two looks are macros: a function would be called after every call by a compiler that inlines nothing. */
#define rcl_unwinding() (rcl_unwinding_exception != 0)
/* Cleanup starts: the exception moves from the slot to the function that cleans up, so that the calls its
   cleanup makes return as calls do. */
#define rcl_unwind_caught(exception)                                                                               \
    (rcl_unwinding_exception != 0 && (*(exception) = rcl_unwinding_exception, rcl_unwinding_exception = 0, true))
/* Cleanup is over: the exception goes back to the slot and on to the caller. */
static inline void rcl_unwind_resume(void *exception) { rcl_unwinding_exception = exception; }
/* What `_Unwind_RaiseException` does here. */
static inline void rcl_unwind_raise(void *exception) { rcl_unwinding_exception = exception; }
static inline void rcl_unwind_terminate(void)
{
    fprintf(stderr, "panic in a function that cannot unwind\n");
    abort();
}
static inline int32_t rcl_catch_unwind(void (*try_fn)(uint8_t *), uint8_t *data, void (*catch_fn)(uint8_t *, uint8_t *))
{
    void *exception;
    try_fn(data);
    if (!rcl_unwind_caught(&exception))
        return 0;
    catch_fn(data, (uint8_t *)exception);
    return 1;
}