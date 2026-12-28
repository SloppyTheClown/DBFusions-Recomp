# Changing Zakuro
The build puts the patches in `runtime/zakuro_patches/` on a copy of Zakuro; the clone stays as it is. To change them, open them
as commits, edit and commit there, and save them back:
```
python runtime/edit_zakuro_patches.py open <parent>/References/zakuro <new folder>
python runtime/edit_zakuro_patches.py save <that folder>
```
The top of that script says how to change an existing patch and how to move to a newer Zakuro.
