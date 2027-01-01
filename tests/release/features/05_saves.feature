@run-build
Feature: A player never loses progress

  @blocker
  Scenario: A save from the last release still loads
    Given saves made with each published version
    When the new version loads them
    Then money, team, characters, moves and story progress are the same

  @blocker
  Scenario: Saving and loading changes nothing
    Given a save far into the game
    When it is loaded, saved in the game and loaded again
    Then team, items, moves and story progress are the same

  @blocker
  Scenario Outline: A bad moment does not destroy the save
    Given a game that is saving
    When <accident>
    Then the save or its newest backup still loads

    Examples:
      | accident                |
      | the program is killed   |
      | the disk is full        |
      | the save file is locked |

  @blocker
  Scenario: Old backups are only thinned out as set
    Given ten automatic backups and a limit of ten
    When the game saves again
    Then the oldest automatic backup is gone
    And backups the player made by hand are all still there

  @blocker
  Scenario: Saves with added characters split and join without loss
    Given real and made-up saves with characters from mods
    When they are split for the original game and joined again
    Then they are the same as before, byte for byte

  @blocker
  Scenario: A mod that is removed does not break the save
    Given a save with a character from a mod in the team
    When the mod is switched off and the save is loaded
    Then the game says what is missing or replaces it, and does not crash
    And with the mod back on the character is there again

  Scenario: The Save Editor backs up first
    When the Save Editor changes a save
    Then a copy from before the change is in the backups

  Scenario: A 2.2.0 save without the update is kept safe
    Given a save from the updated game and no update in the roms folder
    When the program starts
    Then it warns and offers a backup before a new save is made
