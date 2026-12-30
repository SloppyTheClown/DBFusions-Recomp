// SHA-256 (FIPS 180-4) and HMAC (RFC 2104)
#include "app.h"

static const u32 K[64] = {
	0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
	0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
	0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
	0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
	0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
	0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2};

#define ROR(x, n) ((x) >> (n) | (x) << (32 - (n)))

// All of a build goes through this on a 268 MHz processor, so its rounds are written out: nothing is moved between the eight values,
// they change their names, and the schedule needs 16 words
#define S(i) (w[(i) & 15] += (ROR(w[((i) + 14) & 15], 17) ^ ROR(w[((i) + 14) & 15], 19) ^ w[((i) + 14) & 15] >> 10) + w[((i) + 9) & 15] + \
	(ROR(w[((i) + 1) & 15], 7) ^ ROR(w[((i) + 1) & 15], 18) ^ w[((i) + 1) & 15] >> 3))
#define GIVEN(i) w[i]
#define ROUND(a, b, c, d, e, f, g, h, i, word) do { \
	u32 one = h + (ROR(e, 6) ^ ROR(e, 11) ^ ROR(e, 25)) + (g ^ (e & (f ^ g))) + K[i] + (word); \
	d += one; \
	h = one + (ROR(a, 2) ^ ROR(a, 13) ^ ROR(a, 22)) + ((a & b) | (c & (a | b))); \
} while (0)
#define EIGHT(i, W) do { \
	ROUND(a, b, c, d, e, f, g, h, (i), W(i)); ROUND(h, a, b, c, d, e, f, g, (i) + 1, W((i) + 1)); \
	ROUND(g, h, a, b, c, d, e, f, (i) + 2, W((i) + 2)); ROUND(f, g, h, a, b, c, d, e, (i) + 3, W((i) + 3)); \
	ROUND(e, f, g, h, a, b, c, d, (i) + 4, W((i) + 4)); ROUND(d, e, f, g, h, a, b, c, (i) + 5, W((i) + 5)); \
	ROUND(c, d, e, f, g, h, a, b, (i) + 6, W((i) + 6)); ROUND(b, c, d, e, f, g, h, a, (i) + 7, W((i) + 7)); \
} while (0)

static void block(u32 *s, const u8 *p)
{
	u32 w[16], a = s[0], b = s[1], c = s[2], d = s[3], e = s[4], f = s[5], g = s[6], h = s[7];
	memcpy(w, p, sizeof w);
	for (int i = 0; i < 16; i++) w[i] = __builtin_bswap32(w[i]);
	EIGHT(0, GIVEN);
	EIGHT(8, GIVEN);
	for (int i = 16; i < 64; i += 8) EIGHT(i, S);
	s[0] += a, s[1] += b, s[2] += c, s[3] += d, s[4] += e, s[5] += f, s[6] += g, s[7] += h;
}

void sha_start(Sha *sha)
{
	static const u32 first[8] = {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19};
	memcpy(sha->state, first, sizeof first);
	sha->used = 0;
	sha->length = 0;
}

void sha_add(Sha *sha, const void *data, size_t length)
{
	const u8 *p = data;
	sha->length += length;
	if (sha->used) {
		size_t part = 64 - sha->used < length ? 64 - sha->used : length;
		memcpy(sha->block + sha->used, p, part);
		sha->used += part, p += part, length -= part;
		if (sha->used < 64) return;
		block(sha->state, sha->block);
		sha->used = 0;
	}
	for (; length >= 64; p += 64, length -= 64) block(sha->state, p);
	memcpy(sha->block, p, length);
	sha->used = length;
}

void sha_end(Sha *sha, u8 out[SHA_SIZE])
{
	u64 bits = sha->length * 8;
	sha->block[sha->used++] = 0x80;
	if (sha->used > 56) {
		memset(sha->block + sha->used, 0, 64 - sha->used);
		block(sha->state, sha->block);
		sha->used = 0;
	}
	memset(sha->block + sha->used, 0, 56 - sha->used);
	for (int i = 0; i < 8; i++) sha->block[56 + i] = bits >> (56 - 8 * i);
	block(sha->state, sha->block);
	for (int i = 0; i < SHA_SIZE; i++) out[i] = sha->state[i / 4] >> (24 - 8 * (i % 4));
}

void sha256(const void *data, size_t length, u8 out[SHA_SIZE])
{
	Sha sha;
	sha_start(&sha);
	sha_add(&sha, data, length);
	sha_end(&sha, out);
}

void hmac_start(Hmac *hmac, const u8 key[SHA_SIZE])
{
	u8 inner[64];
	for (int i = 0; i < 64; i++) {
		u8 byte = i < SHA_SIZE ? key[i] : 0;
		inner[i] = byte ^ 0x36;
		hmac->outer_key[i] = byte ^ 0x5c;
	}
	sha_start(&hmac->inner);
	sha_add(&hmac->inner, inner, 64);
}

void hmac_add(Hmac *hmac, const void *data, size_t length) { sha_add(&hmac->inner, data, length); }

void hmac_end(Hmac *hmac, u8 out[SHA_SIZE])
{
	Sha outer;
	sha_end(&hmac->inner, out);
	sha_start(&outer);
	sha_add(&outer, hmac->outer_key, 64);
	sha_add(&outer, out, SHA_SIZE);
	sha_end(&outer, out);
}

bool same_bytes(const u8 *a, const u8 *b, size_t length)
{
	u8 difference = 0;
	while (length--) difference |= *a++ ^ *b++;
	return !difference;
}
