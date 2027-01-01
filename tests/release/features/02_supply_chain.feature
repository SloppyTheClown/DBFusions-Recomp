@run-build
Feature: The parts we build from are known and safe

  @blocker @new
  Scenario Outline: No library with a known hole
    When the libraries of the <program> are looked up in the OSV database
    Then none has a known hole that we have not judged and written down

    Examples:
      | program           |
      | game              |
      | relay             |
      | 3DS update sender |

  @blocker @new
  Scenario: Libraries only change on purpose
    When the lock files are compared with the last release
    Then each new or changed library is listed in the report with the reason
    And the build uses exactly the locked versions

  @new
  Scenario: Every library's licence is in the zip
    When the licence list is made again
    Then it equals the one in the release

  @new
  Scenario: Our changes to Zakuro still apply cleanly
    Given a fresh copy of the emulator at the version we use
    When all our patches are applied
    Then none is refused and none is left out
