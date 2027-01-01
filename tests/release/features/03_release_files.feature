@run-build
Feature: The files players download are complete, clean and really ours
  All of these run on the finished zip and AppImage, never on the build folder.

  @blocker
  Scenario: The zip has exactly the files on the list
    Given the finished Windows zip
    When it is unpacked into an empty folder
    Then it has every file on the release list and no other

  @blocker
  Scenario: The AppImage has exactly the files on its list
    Given the finished Linux AppImage
    When it is unpacked into an empty folder
    Then it has every file on its own release list and no other

  @blocker
  Scenario: No game and no private data in the zip
    When every file in the zip is searched
    Then there is no ROM and no 3DS build of the game
    And there is no user name or folder of this PC
    And it is not our own developer build

  @blocker
  Scenario: No game and no private data in the AppImage
    When every file in the AppImage is searched
    Then there is no ROM and no 3DS build of the game
    And there is no user name or folder of this PC
    And it is not our own developer build

  @blocker @new
  Scenario: The program has the code of all six game versions
    When the finished program is asked which versions it has the code of
    Then none of the six is missing

  @blocker
  Scenario: One version number everywhere
    When the version is read from the program, version.txt, the file names and the tag
    Then all of them are the same
    And it is higher than the last release

  @connected
  Scenario: Windows Defender finds nothing
    When the finished zip is scanned on this PC
    Then nothing is reported

  @blocker @new @run-after
  Scenario: What was tested is what gets published
    Given a test report that names the SHA-256 of each file
    When the files are downloaded again from GitHub after publishing
    Then their SHA-256 is the same as in the report

  Scenario: The zip is signed with our key
    Given the finished zip and its signature
    When the updater of this version checks them
    Then the signature is right and made with a key that this version knows
