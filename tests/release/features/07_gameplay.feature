@run-release @heavy
Feature: The game plays as it should

  @blocker @have
  Scenario Outline: Known places still look right
    Given a saved state in <place>
    When it runs for 600 pictures with the same buttons as last time
    Then the pictures equal the approved ones except for the allowed difference

    Examples:
      | place                 |
      | the first room        |
      | the open field        |
      | a battle              |
      | the Character List    |
      | the fusion machine    |
      | the shop              |

  @blocker @have
  Scenario: Our own functions behave like the original
    When the scenes are played with the original code beside ours
    Then no function gives another result than in the last release's list

  @blocker @new
  Scenario: A battle from start to end
    Given a team that is strong enough
    When the battle is won
    Then experience is given and the player is back in the field

  @new
  Scenario: Two hours of random buttons
    When eight games get random buttons in parallel, two hours of play in all
    Then none crashes or hangs
    And memory use does not keep growing

  @have
  Scenario: Timing does not change the outcome
    When many short runs start with different timing
    Then all of them get to the same place

  @new
  Scenario Outline: Every language opens the main pages
    Given the game in <language>
    When the main menu pages are opened
    Then no text is missing or cut off

    Examples:
      | language |
      | English  |
      | German   |
      | Spanish  |
      | French   |
      | Italian  |
      | Japanese |

  @person
  Scenario: Half an hour of normal play
    Given the finished zip and the user's own copy of a save
    When a person plays the field, a battle, a fusion and the shop
    Then picture, sound and controls feel right
