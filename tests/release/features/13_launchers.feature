@run-release
Feature: The game starts from where players start it
  Steam and RecompLauncher are stand-ins in the automatic tests. The user's own are never touched.

  @blocker
  Scenario: The file for RecompLauncher fits the program
    When recomplauncher.json is compared with the program
    Then every option, setting and folder in it exists

  @have
  Scenario Outline: Add to Steam leaves other games alone
    Given a copy of Steam's shortcut files on <system>
    When our shortcut is added twice
    Then it is there once and every other shortcut is unchanged

    Examples:
      | system  |
      | Windows |
      | Linux   |

  @have
  Scenario: Achievements are given once and for the right thing
    Given a stand-in for the launcher
    When the conditions of the achievements are met
    Then each is reported once

  @blocker @person @run-after
  Scenario: The real launcher installs and starts the release
    When the user installs the new version with RecompLauncher
    Then it starts and the old saves are there
