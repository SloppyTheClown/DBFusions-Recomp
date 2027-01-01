@run-push
Feature: Our tests never harm or disturb the user

  @blocker
  Scenario: Nothing of the user's is changed
    Given the SHA-256 of the user's saves, settings, mods and Steam shortcuts
    When the whole test run is over
    Then none of them has changed

  @blocker
  Scenario: The tests stay out of the way
    When the test run opens windows
    Then none ever takes the focus
    And all of them lie on the test screen, behind the user's windows

  @new
  Scenario: The tests make no sound
    When programs run in the tests
    Then none of them plays a sound

  @blocker
  Scenario: Nothing is left running
    When the test run is over or was broken off
    Then every program it started has ended by itself

  @blocker
  Scenario: A test that did not run is not a pass
    When a scenario is skipped, missing its script or broken off
    Then the report shows it as open and the release is refused

  @new
  Scenario: The tests can fail
    Given a program with a planted fault for each blocking feature
    When the tests run
    Then each planted fault is found
