@run-release @heavy
Feature: Playing with strangers is safe
  Every test has a relay of its own on 127.0.0.1. The live relay is never attacked.

  @blocker
  Scenario Outline: Two players finish a battle
    Given <one> and <other> on a relay of their own
    When they meet and fight until one gives up
    Then both see the same result and can play again

    Examples:
      | one              | other             |
      | the Windows zip  | the Windows zip   |
      | the Windows zip  | the AppImage      |
      | the Windows zip  | the last release  |
      | the Windows zip  | the 3DS build     |

  @blocker
  Scenario Outline: A changed game can't crash an honest one
    Given an opponent whose game sends <bad data>
    When an honest player meets them
    Then the honest player's game goes on
    And its save is unchanged

    Examples:
      | bad data                                 |
      | a mod list that is far too long          |
      | a network block of the wrong size        |
      | a length that is larger than the message |
      | random bytes in the middle of a battle   |
      | a StreetPass pass with impossible values |

  @blocker
  Scenario: The relay stands up to attacks
    When the relay is flooded, stalled, filled up and sent garbage
    Then it keeps running within its memory
    And honest players still meet

  Scenario Outline: A bad connection ends fairly
    Given a connection that is <bad>
    When two players fight
    Then the battle goes on or both are told that it ended

    Examples:
      | bad                     |
      | slow and uneven         |
      | stuck for ten seconds   |
      | cut in the middle       |

  @blocker
  Scenario: Players learn nothing private about each other
    When everything one player receives in a match is recorded
    Then the other's internet address, user name and folders are not in it

  @new @gap
  Scenario: A room opened without the relay is protected
    Given a player who opens a direct room with a password
    When many connections come at once
    Then their number is limited
    And the password can't be read on the way

  Scenario: Different mods are noticed before the battle
    Given two players whose battle mods differ
    When they choose their teams
    Then what the other does not have can't be used, and the game says so
