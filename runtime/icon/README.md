# The program's icon

`dbfusions.png` is by Kaishin, who released it into the public domain: [Dragonballstar.png](https://commons.wikimedia.org/wiki/File:Dragonballstar.png)
on Wikimedia Commons (unchanged, 500 x 500). The rest is made from it: `dbfusions_64.png` is the windows' icon (`../window_icon.rs`), `dbfusions.ico` has
the sizes from 16 to 256, and `dbfusions.res` is that as a resource, which the linker puts into the game and the mod loader.
After changing the picture, make the .ico and `_64.png` again with any image program, then:

    rc.exe /nologo /fo dbfusions.res dbfusions.rc
