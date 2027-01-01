@run-build
Feature: A new player gets into the game
  Each scenario begins with the unpacked zip in an empty folder and settings of its own.

  @blocker
  Scenario: No game files yet
    When the program starts
    Then the setup window says which files are missing
    And nothing crashes

  @blocker
  Scenario Outline: Wrong files get a clear answer
    Given a file that is <wrong> in the roms folder
    When the program starts
    Then the line for that file is red and says why
    And the game does not start with it

    Examples:
      | wrong                         |
      | empty                         |
      | not a 3DS game                |
      | encrypted                     |
      | cut off                       |
      | the update of another region  |

  @blocker
  Scenario Outline: Every version of the game loads a save
    Given the <region> game, version <version>
    When it starts with a save of that version
    Then the player stands in the first room

    Examples:
      | region   | version |
      | American | 1.0.0   |
      | American | 2.2.0   |
      | European | 1.0.0   |
      | European | 2.2.0   |
      | Japanese | 1.0.0   |
      | Japanese | 2.2.0   |

  @blocker
  Scenario: Looking into the options first is fine
    Given the American game and a save
    When Options is opened and left before the adventure, four times
    Then the player stands in the first room each time

  @blocker
  Scenario: A new save reaches the game
    When a new game is started with the mods that are on by default
    Then character creation opens and 3000 pictures later the game still runs

  @blocker
  Scenario Outline: A character can be created again after Reset
    Given a new game with <screens>
    When a character is created, the game is reset and another one is created
    Then the story began both times

    Examples:
      | screens     |
      | two screens |
      | One Screen  |

  Scenario: Several games ask once which to play
    Given the American and the Japanese game
    When the player chooses the American one and starts again later
    Then the American game starts without asking

  Scenario Outline: Awkward folders still work
    Given the program lies in <folder>
    When the game is played
    Then it plays and writes its saves

    Examples:
      | folder                             |
      | a folder with spaces and umlauts   |
      | a folder with Japanese characters  |
      | a very long path                   |

  Scenario: A folder that can't be written to gets a clear message
    Given the program lies in a read-only folder
    When it starts
    Then it says that it can't save there instead of losing progress
