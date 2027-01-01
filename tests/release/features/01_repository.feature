@run-push
Feature: Nothing gets into our GitHub without us
  Whoever gets write access could send every player a bad program.

  @blocker
  Scenario: Nobody else has changed the repository
    Given the state of GitHub after our last push
    When we are about to push
    Then every commit, branch and tag on GitHub is one this PC knows
    And no history was rewritten
    And the people and keys with write access are the same as before

  @blocker
  Scenario: A push that was taken back again is still noticed
    Given somebody pushed a commit and removed it with a force push
    When we are about to push
    Then the check names the push and we do not push

  @blocker
  Scenario: Published files are still the ones we published
    When the release files on GitHub are compared with the list from our last release
    Then each has the same SHA-256 and was uploaded by us

  @blocker
  Scenario Outline: Private things never reach a public repository
    When everything about to be pushed is searched
    Then there is no <private thing> in it

    Examples:
      | private thing                              |
      | game file, or code or art taken from one   |
      | password, key or token                     |
      | name or folder of a user of this PC        |
      | e-mail address other than GitHub's noreply |
      | path of our private workspace              |

  @connected
  Scenario: The automatic job on GitHub can only read
    When the workflow files are read
    Then each has read-only permissions
    And each outside action is pinned to an exact commit
