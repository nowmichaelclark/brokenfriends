# Play session: Mikey plays and sends the playtest

Mikey plays the latest build from GitHub on his own laptop. No model
is necessary. The game records the technical data (R22,
`diagnostics.md`), so Mikey does not need to write numbers.

1. Download and start the newest build (see `game/README.md`, "Play
   the latest build").
2. Play the parts that the ready play rows in `QUEUE.md` name. Do all
   of them in one sitting (R28).
3. When something looks or feels wrong, tap the Back/Select button
   (keyboard: F9). The game saves that moment as a mark. This is also
   how to report a bug: the mark has the seed, the place and a
   picture, so one line of words is enough.
4. If the row names a test, open the dev menu (hold Back), go to
   "Tests," and start it. Wait until it ends.
5. Quit the game. Attach the newest zip from the `playtests/` folder
   next to the game to the chat or to the next Tune session.
6. Optional: write notes about feel and taste, in your own words. You
   can name marks, for example "at mark 3 the bear looked strange."

## Tools you can run

These run on your laptop with no AI and no usage. Open a terminal in
`~/dev/brokenfriends` and type the command.

- **Get the newest build:** `tools/get-build.sh`. It puts the game in
  `~/Games/broken-friends-linux` and prints the command that starts it.
- **See a zone as maps, with no game:** `cd rust && cargo run --release
  -p bf-worldgen --example preview -- --seed 7`. It writes pictures of
  seed 7 (heights, relief, air view, bear's view, water) into
  `rust/preview/`. Give more seeds with more `--seed N`.
- **Watch a play again:** `tools/replay.sh playtests/playtest-NAME.zip
  --watch`. It plays the zip back in a window. `--from 95` runs fast to
  1:35 first. `--game ~/Games/broken-friends-linux` uses the build from
  `tools/get-build.sh`. A tape of the bot works too
  (`playtests/bot-tapes/seed-42.tape`).
- **Check everything:** `tools/check.sh`. It takes about 5 minutes and
  says what fails. `tools/check.sh --quick` skips Godot.

Sessions add a tool here when you can use it too (`tools/README.md`).

## After the play

The Tune session (`/tune`) writes the notes in
`plan/play-notes.md`, changes the values and gives the bugs to the Fix
session.

If the game crashed, start it one more time and quit. The game then
makes the zip of the crashed session.

The Tune session reads `report.md` in the zip first. It looks
at the screenshots of the marks and the frames in `marks/`. It does
not ask Mikey technical questions (R22).
