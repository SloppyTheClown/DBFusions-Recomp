@run-release
@3ds
Feature: The 3DS build and its updater are safe for a real console

  @blocker @new
  Scenario: The 3DS build starts with all its mods
    Given the finished 3DS build in the hidden emulator
    When a save is loaded
    Then the field appears and the mod menu opens

  @blocker @have
  Scenario Outline: The updater refuses what it should not install
    When the updater is offered <something bad>
    Then it installs nothing and says why

    Examples:
      | something bad                  |
      | a file for another game        |
      | a damaged piece                |
      | an offer without the right key |

  @blocker @have
  Scenario: An interrupted transfer is taken up again
    Given a transfer that is cut several times
    When the console is connected again
    Then the right build is installed in the end

  @blocker @have
  Scenario: The save is copied before each install
    When an update is installed
    Then a copy of the save from before is on the SD card and on the PC

  @blocker @person
  Scenario: A real 3DS takes the update
    Given the user's 3DS with a backup of its save
    When the update is sent and the game is started
    Then the save is there and the game plays
