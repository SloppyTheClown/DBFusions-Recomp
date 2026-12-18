// NOT BYTE-MATCHED. Kind: mod. Origin: this project.
// Changes: honours the capacity argument, which retail ignores. Every caller that passes an array
// has room for 0x158 (344) entries, so retail writes past it when one character takes part in more
// EX fusions than that. Extra fusions are left out of the list instead.
// Tested: not tested.
typedef unsigned int u32;

// One record of battle/pac/ex_fusion_chara_no_param (0x4C bytes).
struct ExFusionRecord {
    u32 resultId;        // +0
    u32 ingredientA;     // +4
    u32 ingredientB;     // +8
    char pad0C[0x4C - 0xC];
};

struct ExFusionTable {
    void* heap;              // +0
    ExFusionRecord* records; // +4
    u32 count;               // +8: file size / 0x4C
};

// Collect the EX fusions one character takes part in. `records` and `partners` are optional.
// 0x592590 and 0x592C48 pass neither and capacity 0 just to get the count, so that stays unbounded.
extern "C" u32 FUN_005929b4(ExFusionTable* table, u32 characterId, ExFusionRecord** records, u32* partners, u32 capacity)
{
    if (characterId == 0x30000) characterId = 0; // the created character is stored as id 0
    if (!records && !partners) capacity = 0xFFFFFFFF;
    u32 found = 0;
    ExFusionRecord* record = table->records;
    for (u32 left = table->count; left != 0 && found < capacity; left--, record++) {
        u32 partner;
        if (record->ingredientA == characterId) partner = record->ingredientB;
        else if (record->ingredientB == characterId) partner = record->ingredientA;
        else continue;
        if (records) records[found] = record;
        if (partners) partners[found] = partner;
        found++;
    }
    return found;
}
