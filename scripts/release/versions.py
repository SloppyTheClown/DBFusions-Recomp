"""The order of our version numbers, the same as `compare` in runtime/update_files.rs: 0.3.2-alpha < 0.3.2 < 0.3.2.1 < 0.3.2-dev-1 < 0.3.2-dev-10 < 0.3.3"""
import re


def dev_number(version):
    """The N of 0.3.2-dev-N, None for others."""
    match = re.fullmatch(r'v?[0-9.]+-dev-([0-9]+)', version)
    return int(match[1]) if match else None


def order(version):
    """Something to compare and sort versions by."""
    numbers, _, stage = version.removeprefix('v').partition('-')
    numbers = [int(number) for number in numbers.split('.')]
    numbers += [0] * (4 - len(numbers))
    dev = dev_number(version)
    numbers.insert(3, 0 if dev is None else dev + 1)
    if dev is not None:
        stage = ''
    return numbers, not stage, [(not part.isdigit(), int(part) if part.isdigit() else 0, part) for part in stage.split('.')]
