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

static void block(u32 *s, const u8 *p)
{
	u32 w[64], v[8];
	for (int i = 0; i < 16; i++, p += 4) w[i] = (u32)p[0] << 24 | p[1] << 16 | p[2] << 8 | p[3];
	for (int i = 16; i < 64; i++) {
		u32 a = w[i - 15], b = w[i - 2];
		w[i] = w[i - 16] + (ROR(a, 7) ^ ROR(a, 18) ^ a >> 3) + w[i - 7] + (ROR(b, 17) ^ ROR(b, 19) ^ b >> 10);
	}
	memcpy(v, s, sizeof v);
	for (int i = 0; i < 64; i++) {
		u32 one = v[7] + (ROR(v[4], 6) ^ ROR(v[4], 11) ^ ROR(v[4], 25)) + ((v[4] & v[5]) ^ (~v[4] & v[6])) + K[i] + w[i];
		u32 two = (ROR(v[0], 2) ^ ROR(v[0], 13) ^ ROR(v[0], 22)) + ((v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]));
		v[7] = v[6], v[6] = v[5], v[5] = v[4], v[4] = v[3] + one;
		v[3] = v[2], v[2] = v[1], v[1] = v[0], v[0] = one + two;
	}
	for (int i = 0; i < 8; i++) s[i] += v[i];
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
