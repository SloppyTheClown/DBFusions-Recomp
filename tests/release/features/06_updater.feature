@run-release @heavy
Feature: An update is safe and can be trusted
  This is the one way we put programs on other people's computers.

  Background:
    Given a stand-in for GitHub on this PC

  @blocker
  Scenario: The last release updates to this one
    Given the last published version in a folder of its own
    When the player accepts the update
    Then the new version starts
    And ROMs, saves, backups, mods and settings are unchanged

  @blocker
  Scenario Outline: A bad update is refused
    Given this version, built to take updates signed with a key for tests
    When the offered update <is bad>
    Then it is not installed
    And the old version still starts

    Examples:
      | is bad                                    |
      | has another SHA-256                       |
      | has no SHA-256                            |
      | is cut off                                |
      | has a file that would leave the folder    |
      | does not hold our program                 |
      | is older than the installed version       |

  @blocker
  Scenario Outline: An interrupted update does no harm
    Given this version, built to take updates signed with a key for tests
    When <accident> during the update
    Then the old or the new version starts, never a mix of both

    Examples:
      | accident                   |
      | the connection breaks      |
      | the disk is full           |
      | the program is killed      |
      | a file is in use           |

  @blocker
  Scenario: An update signed by us is installed
    Given this version, built to take updates signed with a key for tests
    When it is offered an update with that signature
    Then it installs it
    And ROMs, saves, backups, mods and settings are unchanged

  @blocker
  Scenario Outline: An update somebody else put on GitHub is refused
    Given the finished program of this version
    And an update with a right SHA-256 but <signature>
    When it is offered
    Then the game does not install it and says why

    Examples:
      | signature                |
      | without a signature      |
      | signed by somebody else  |
      | with a broken signature  |

  Scenario: No internet is no problem
    Given the finished program of this version
    And GitHub can't be reached
    When the game starts
    Then it starts as fast as always and the game can be played
