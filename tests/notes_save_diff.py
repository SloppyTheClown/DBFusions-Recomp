"""notes_save_diff.py <dump> <dump>...: ranges in which memory dumps of the save object differ from the first one."""
import sys
first = open(sys.argv[1], 'rb').read()
for name in sys.argv[2:]:
    other = open(name, 'rb').read()
    ranges = []
    for i in range(0, min(len(first), len(other)), 4):
        if first[i:i + 4] != other[i:i + 4]:
            if ranges and i - ranges[-1][1] <= 8: ranges[-1][1] = i
            else: ranges.append([i, i])
    print(name.split('drive/')[-1][:12], len(ranges), 'ranges')
    for a, b in ranges[:25]: print(f'  +{a:#x}..{b + 4:#x}', first[a:a + 8].hex(), other[a:a + 8].hex())
