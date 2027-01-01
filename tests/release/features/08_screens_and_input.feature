@run-release
Feature: Everything can be read and reached

  @blocker @have
  Scenario Outline: Nothing lies over anything else
    Given a window of <size>
    When each One Screen page and each window of the program is opened
    Then no text or button is covered or outside the window

    Examples:
      | size                      |
      | 1280 x 800 (Steam Deck)   |
      | 1920 x 1080               |
      | 2560 x 1440               |

  @new
  Scenario Outline: Settings survive a restart
    When <setting> is changed and the program is started again
    Then it is still as the player set it

    Examples:
      | setting              |
      | the screen layout    |
      | the volume           |
      | a keyboard key       |
      | a controller button  |
      | full screen          |

  @new
  Scenario: A controller can come and go
    Given a game that is running
    When the controller is taken away and comes back
    Then it works again without a restart

  @have
  Scenario: Every question in the game can be answered
    When each question of the PC and the 3DS build is drawn
    Then both answers can be chosen by touch and by button

  @person
  Scenario: The first window works with a controller only
    Given a Steam Deck in Gaming Mode
    When the program starts for the first time
    Then a person can add the files and start the game without mouse and keyboard
