@run-build
Feature: Mods and cheats are fun, not a danger

  @blocker
  Scenario: Good mod packages are read right
    Given our test packages
    When they are installed
    Then the game files made from them are right, byte for byte
    And the game starts with them on a new and on an old save

  @blocker
  Scenario Outline: A harmful mod can't leave its box
    Given a mod package that <attack>
    When it is installed and the game starts
    Then it is refused with a message
    And no file outside the mod folder was made or changed

    Examples:
      | attack                                      |
      | has a file name that climbs out of the folder |
      | has an absolute path or a link in it        |
      | unpacks to hundreds of gigabytes            |
      | has a mod.json with five million brackets   |
      | has a program in it                         |

  @blocker
  Scenario: Damaged pictures and models can't end the game
    Given a mod whose pictures and models are rubbish
    When the game is played with its character in the team
    Then the game goes on

  Scenario: The converter stops a huge archive while unpacking
    Given an archive that would fill the temporary drive
    When the converter opens it
    Then it stops at the limit, not after everything is unpacked

  Scenario: A texture pack of more than 4 GB can be used
    When a texture pack of more than 4 GB is converted, read and unpacked for the game
    Then every picture arrives whole

  @blocker
  Scenario Outline: A cheat script can't reach the PC
    When a cheat script tries to <do something>
    Then it fails and the game goes on

    Examples:
      | do something            |
      | read or write a file    |
      | start a program         |
      | open a connection       |
      | use up all memory       |
      | run forever             |

  @blocker
  Scenario: The Mods window and the command line tool agree
    When both get the same random installs, moves, choices and removals
    Then both mods folders are the same after every step

  @have
  Scenario: Every cheat still does what it says
    When each cheat is compared with the code it replaces
    Then the same memory changes

  @blocker
  Scenario: Our mods find their places in all six versions
    When the addresses of each mod are moved to each version
    Then every one is found, or the mod is switched off there

  @blocker
  Scenario: A save with every character place in use loads and saves
    Given a save and a mod that fill every character place
    When the game loads it and saves it
    Then every character is still there

  @have
  Scenario: The character limit holds with every place in use
    Given a save and a package that fill every character place
    When the lists, the fusion machine and a battle are opened
    Then the game runs and shows the last character
