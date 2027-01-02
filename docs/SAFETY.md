# What must not go wrong

Each hazard, what prevents it, and the test that shows it. This is an engineering list, not
a certification. **The app has only been used with simulated data.** Review this page again
when the first real link is added.

## Commands

| Hazard | Safeguard | Shown by |
|---|---|---|
| A critical command is sent by a slip | It needs a press and hold of 0.9 s | `commands.spec.js`: "a critical command needs a press and hold" |
| A value outside its range is sent | The form and the command box refuse it | `commands.spec.js`: "a value outside its range cannot be sent" |
| A command is thought to be done when it is not | "Completed" needs a report from the spacecraft. Otherwise the screen says "not confirmed", or "Completion is not reported" for cFS | `commanding.rs`: `without_acknowledgement_only_failures_are_reported`, `every_standard_tells_what_it_can` |
| cFS counters that were reset look like an acceptance | A rise larger than the number of waiting commands is not believed. The command shows as "not confirmed" | `commands.rs`: `counters_that_were_reset_accept_nothing` |
| An F´ failure is explained wrongly | Failure numbers are read as `Fw.CmdResponse` defines them. "Cleared" and "untracked" mean unknown, not failed | `fprime.rs`: `failures_are_named_as_fprime_defines_them` |
| An event from the spacecraft is lost or given to the wrong app (cFS, F´) | It is listed even if unrecognised. cFS goes by the app name in the event. Unknown severity shows as Medium | `messages.rs`: `events_from_nowhere_are_kept_and_not_given_to_another_app`, `cfs.rs`: `an_event_with_another_text_length_is_not_lost`, `fprime.rs`: `an_event_with_other_arguments_is_not_lost` |
| A sequence goes on after a failure | Queues stop. Runsheets stop and ask a person | `running.rs`: `nothing_is_sent_after_a_failure`, `a_failure_stops_everything_until_someone_decides` |
| A time-tagged command runs at the wrong time | A time that has passed, or is under 5 s away, is refused. It never becomes tomorrow | `commanding.rs`: `a_bad_release_time_is_stopped_on_the_ground` |

A raw packet with a wrong checksum **can** be sent, on purpose, to test how a subsystem reacts. The
command box says that it is wrong.

### What cFS and F´ cannot tell

Neither names the exact command in its answer, so these remain:

- **cFS:** a restart while a counter is at 255 looks like one acceptance. Commands from another
  sender move the same counters. If an accepted answer matters, check the value in telemetry.
- **F´:** identical commands are answered oldest first. A lost event can give the next one's result
  to the earlier command. A project that hides opcodes in events cannot be matched at all.

## Telemetry

| Hazard | Safeguard | Shown by |
|---|---|---|
| An old value is taken for a live one | A value that stops coming turns stale, with its own colour and icon, and the chart line breaks | `health.rs`: `silence_is_stale_and_bad_news_afterwards_is_not_delayed` |
| A damaged value is believed | Values of a packet with a wrong checksum are never used | `telemetry.rs`: `damaged_packets_are_kept_but_not_believed` |
| Damage cannot be detected | cFS telemetry and all F´ packets have no checksum of their own. The packet page says "Not checked", never "correct" | `standards.spec.js`: "says whether telemetry was checked for damage" |
| Lost packets go unnoticed | Gaps in the sequence count are marked under every chart | `telemetry.rs`: `a_missing_packet_lies_between_its_neighbours` |
| Time asleep looks like a quiet spacecraft | It is left empty | `telemetry.rs`: `time_asleep_is_left_empty_and_quickly_passed` |
| Simulated data is taken for real | "Simulated data" stays in the top bar | by eye |
| A value that is worked out uses an old value of another | Without a present value for each of them there is no result, and it turns stale | `mission/formula.rs`: `without_all_values_there_is_no_result`, `telemetry.rs`: `a_worked_out_value_ends_with_what_it_is_made_of` |

## The program

| Hazard | Safeguard | Shown by |
|---|---|---|
| Unexpected bytes stop the app | Calls that can stop it do not compile. Random and damaged packets are fed to every decoder | lints in `Cargo.toml`, `proto/tests/any_input.rs` |
| The app stops anyway | A plain page outside the app says so, and offers a reload | `screens.spec.js`: "a crash is explained over whatever was open" |
| Memory grows until it stops | Every list has a limit in `limits.rs` | `soak.rs`, `soak.js` |
| The screen freezes after the laptop slept | At most 60 s are worked through, the rest is skipped | `telemetry.rs`: `time_asleep_is_left_empty_and_quickly_passed` |
| A mistake in the mission file gives wrong values or commands | The file is checked as a whole, every mistake is named with its line, and a file with mistakes is not used. Two messages cannot have the same number | `mission_file.rs` |
| Traffic is counted wrongly, so the wrong message is cut | The total is compared with the bytes of every packet | `traffic.rs`: `every_byte_on_the_link_is_counted_once` |

## The recording

`firstbeep-recorder` is a program of its own, so that it goes on when the screens or the server fail.

| Hazard | Safeguard | Shown by |
|---|---|---|
| A crash elsewhere stops the recording | Separate program. It does not look inside packets, so odd ones cannot upset it. A server that hangs is cut off | `recorder.rs`: `a_server_that_hangs_holds_nobody_up` |
| Something was shown but is not in the recording | Each packet is stored before it is passed on | `recorder.rs`: `being_killed_loses_nothing_that_was_shown` (killed 100 times) |
| Packets are lost while the recorder restarts | The system holds the port and about 8,700 datagrams. Killed 20 times at 1,000 packets a second, 1 or 2 of 8,000 were lost | `held_port.rs` |
| A command is sent but not recorded | It is on the disk before it is sent | `recorder.rs`: `a_command_is_stored_before_it_is_sent` |
| Nobody notices that nothing is recorded | Every screen is told. Telemetry and commanding go on | `recorder.rs`: `when_nothing_can_be_stored_telemetry_goes_on_and_everyone_is_told` |
| Recording is stopped and forgotten | Every page says so. A restart of the recorder records again. Test scripts do not start | `changing.rs`: `a_stop_keeps_nothing_but_the_link_goes_on`; `recordings.rs`: `after_a_stop_screens_go_on_and_can_still_join` |
| Something is lost while a new recording starts | Both files are written by the same thread, one after the other | `changing.rs`: `nothing_is_lost_between_two_sessions` |
| The chosen disk is missing, so nothing is recorded | The usual folder is used, and the page names the missing one | `changing.rs`: `another_folder_is_remembered_but_never_in_the_way` |
| A recording is deleted by mistake | It needs a press and hold. The present one cannot be deleted | `recordings.rs`: `only_old_recordings_can_be_deleted` |
| An import is damaged, fills the disk, or is written to later | It is checked before it is listed, one gigabyte stays free, and the recorder never continues it | `recordings.rs`: `a_recording_survives_being_downloaded_and_imported`; `changing.rs`: `an_imported_recording_is_never_written_to` |
| Losses are not noticed later | Losses, crashes and restarts are noted in the recording. `firstbeep check-recording` lists them | `recorder.rs` |
| Two recorders take telemetry from each other | The second one refuses to start | `recorder.rs`: `a_session_is_continued_after_a_crash_but_not_after_a_stop` |
| Another user of the computer sends commands | The socket belongs to one user, and the system tells who asks | by review of `serve.rs` |

A loss of power can cost the last tenth of a second. Without systemd holding the port, packets
that arrive while the recorder restarts are lost, and only sequence counts show it.

## The server and the screens

| Hazard | Safeguard | Shown by |
|---|---|---|
| Old values are taken for present ones | Without the server or the recorder, time stops, the page turns grey, and a red line says since when | `server.spec.js`: `without the server nothing looks live` |
| Someone believes a command was sent, although they may only look | Everything that commands is grey with a lock, and the reason stands next to it. In a recording as well | `sign-in.spec.js`: `a viewer sees everything and changes nothing` |
| Late values are taken for present ones | The screen measures how old they are. From 2 s on it says so. From 5 s on the page turns grey, a red line gives the reason, and nothing is sent | `slow-link.spec.js`: `late data is not taken for live`; `clock.rs`: `late_messages_do_not_set_the_clock_back` |
| A command arrives long after it was given | It carries the time, and the server refuses it after 5 s. To stop or to pause is never too late | `slow.rs`: `a_command_that_was_long_on_its_way_is_not_sent` |
| Late packets are counted as missing | Time goes on in a session only as far as the server has told | `slow-link.spec.js`: `late data is not taken for live` |
| Data queues up in a slow network, and the screen falls ever further behind | The server sends no more than arrives, and goes on with what is live after 20 s | `slow.rs`: `a_slow_connection_gets_what_has_waited_and_no_more_than_it_can_carry` |
| A connection breaks while the page loads, and it waits forever | It is opened again, and goes on where it was. A download that stops begins again | `slow-link.spec.js`: `a connection that breaks while loading is opened again`, `does not hang` |
| The short session shown at first is taken for the whole one | A line says how much is loaded, and that graphs and lists are not complete yet | `slow-link.spec.js`: `live values come first` |
| Simulated values are taken for real ones | The app has no simulator, so it can only show what a server sends. The public demo is built apart, and says "Simulated" on every page | `server.spec.js`: `never shows the simulator instead`; `demo.spec.js`: `says on every page that the data is simulated` |
| A recording is taken for the present | It says so on every page, and commanding is off | `server.spec.js`: `a recording can be looked at again` |
| Earlier traffic is taken for the present | The page says "Not live" with the times, and the way back is next to it | `traffic.spec.js`: `goes back in time, and the whole page follows` |
| A command fails while the command box is small | The button says how the last command went | `command-box.spec.js`: `is on every page` |
| A value that nobody chose to see is out of limits | The Bench page shows it while it is, and it is always in "Out of limits" and the events | `bench-page.spec.js`: `parameters are chosen and moved` |
| A click spoils the mission file | FirstBeep never writes it. What screens change has files of its own, which are replaced as a whole | `mission_folder.rs`: `what_the_bench_shows_has_a_file_of_its_own` |
| Two people change the same runsheet, and one loses the work | A file is only written if it is still what the screen believes. Otherwise both versions are kept | `mission_folder.rs`: `runsheets_are_files_that_nobody_loses`; `sheet_files.rs` |
| A mistake in a file that a screen wrote keeps the server from starting | What cannot be read or does not exist is left out | `mission_folder.rs`: `a_broken_bench_file_keeps_nobody_from_working` |
| Screens show different things | All read the same numbered records | `server.rs`: `every_screen_sees_the_same_records_and_commands` |
| Something is missing after an interruption | Screens ask for the records after the last one they have | `server.rs`: `nothing_is_missed_when_the_server_is_killed` |
| Someone looks at the wrong port or network and waits for telemetry | The Interfaces page shows what the recorder really listens on, whether a network leads to the spacecraft, and if the mission file says something else | `interfaces.spec.js`: `says which port`, `says when the mission file wants something else` |
| Someone else on the network sends commands | The server listens on its own computer only. Other devices can only look, until whoever has control hands it to them. With users, everyone has to sign in as well | `server.rs`: `others_can_only_look_and_other_pages_are_turned_away` |
| Another web page reads telemetry under a name of its own | Without users, only numbers, `localhost`, this computer's own name and Tailscale names are answered | `web.rs`: `a_page_under_a_foreign_name_sees_nothing` |
| Another web page sends commands through the browser | Connections from other pages are refused. Commands from this computer need an address that is a number or `localhost`, because any page can make a name lead here | the same test; `web.rs`: `only_this_computer_counts_as_here` |
| A command is sent twice | Nothing is sent again by itself, also not after a crash. The one exception are the `on-start` packets, see below | by review of `server/src/recorder.rs` |
| A queue or runsheet ends halfway because a page was closed | The server carries them out, and every screen shows them | `runs.rs`: `a_queue_goes_on_when_every_screen_is_closed` |
| Two people command at the same time | One has control, and the server refuses commands from all others. Only one queue, runsheet, procedure or test runs at a time | `control.rs`: `control_is_asked_for_handed_over_and_taken_back`; `runs.rs`: `everyone_can_steer_a_runsheet_and_only_one_thing_runs` |
| Control moves without anyone wanting it | A broken connection, a restart or no answer moves nothing. Only handing over does, or taking it on the computer of the server or as an admin | `control.rs`: `a_broken_connection_or_a_restart_moves_nothing`, `whoever_asks_and_leaves_does_not_ask_any_more` |
| Control goes to the wrong person | No two have the same name, and only someone who is connected can get it | `server/src/control.rs`: `names_are_short_plain_and_never_the_same` |
| Nobody knows who had control | The recording says when it moved, and whose each command was | `control_is_asked_for_handed_over_and_taken_back` |
| Something goes on by itself after the server has crashed | It is marked as ended, with the reason. A person has to start it again | `runs.rs`: `what_was_running_when_the_server_ended_is_shown_as_interrupted` |
| Nobody sees an alert because no page was open | The server watches them, and each one is recorded | `runs.rs`: `alerts_are_watched_without_a_screen_and_kept` |
| Telemetry stays off after the spacecraft has restarted | While nothing arrives, the `on-start` packets are sent again after 6 s, then less often, at most once a minute. `start-again=#false` turns this off | `runs.rs`: `a_silent_spacecraft_is_told_to_start_again` |
| Nobody knows later what sent a command | The recording says which runsheet, queue or test it was, or that it was FirstBeep itself | `runs.rs`: `a_queue_goes_on_when_every_screen_is_closed` |

## Signing in

These count as soon as there is a user, see the [user guide](USER-GUIDE.md).

| Hazard | Safeguard | Shown by |
|---|---|---|
| Someone who has not signed in sees or changes something | Only the page itself and `/sign-in` are open. A new address needs a sign-in unless someone decides otherwise | `sign_in.rs`: `with_users_nothing_but_the_page_is_there_for_strangers`, `another_way_to_write_an_address_opens_nothing` |
| Someone does more than their role allows | One type says what a role may do, for the live connection and for all addresses | `sign_in.rs`: `each_role_may_command_or_not`, `each_role_may_change_what_it_should` |
| A mistake in the users file lets everyone in | A file that is damaged, empty, open to others or suddenly gone lets nobody in | `sign_in.rs`: `a_broken_users_file_lets_nobody_in`; `access/tests.rs` |
| Someone who was removed goes on commanding | The session is looked up for every message, and the connection is cut within a second | `sign_in.rs`: `whoever_signs_out_or_is_removed_is_cut_off` |
| Passwords are guessed | After 5 wrong ones for a name or 20 from an address, one has to wait, up to 5 minutes. An unknown name gets the same answer after the same time | `sign_in.rs`: `wrong_passwords_are_refused_and_soon_have_to_wait` |
| A stolen file gives passwords or sessions away | Files hold only what they cannot be worked out from, and only their owner can read them | `sign_in.rs`: `the_cookie_is_well_guarded` |
| Another web page uses someone's session | The browser does not send the cookie for other sites, and requests from other pages are refused | `sign_in.rs`: `other_pages_are_turned_away_even_from_someone_who_has_signed_in` |
| Nobody knows who sent a command | The name is recorded right before the command | `sign_in.rs`: `the_recording_says_who_did_it` |
| A restart in the middle of a test signs people out | Sessions are kept in a file | `sign_in.rs`: `a_restart_signs_nobody_out` |

## A bad link

| Hazard | Safeguard | Shown by |
|---|---|---|
| A datagram that arrives twice answers two commands | The second one is listed as "received again" and not believed | `bad_link.rs`: `a_datagram_that_comes_twice_is_believed_once` |
| A packet that was overtaken replaces newer values | Its values are not used, even if 500 others overtook it | `packet.rs`: `counts_wrap_around`, `bad_link.rs`: `lost_packets_are_counted_and_overtaken_ones_only_once` |
| A short peak in fast telemetry is missed | Limits and alerts see every value, and charts keep the lowest and highest of each second | `history.rs`: `a_short_peak_between_two_seconds_is_kept` |
| A value hops between warning and alarm, and neither lasts | Each of them counts as at least a warning | `health.rs`: `hopping_between_warning_and_alarm_is_not_overlooked` |
| A number in a command is changed on its way | Whole numbers keep all 64 bits. One that does not fit its field is refused, not cut | `mission_file.rs`: `whole_numbers_keep_all_their_digits` |
| Losses, doubles and wrong order together confuse the screens | Values stay those of the spacecraft in all three standards | `bad_link.rs`: `nothing_wrong_is_shown_whatever_the_link_does` |

## Test scripts

| Hazard | Safeguard | Shown by |
|---|---|---|
| An old value passes a test | Only what arrived after the last command counts | `scripts.rs`: `what_is_not_as_expected_fails_with_its_line`; `running.rs`: `a_value_from_before_the_check_does_not_count` |
| A command that was carried out passes as refused | A refusal is a failure before the start. A later failure needs `fails=True` | by review of `judge` in `functions.rs` |
| The answer to one command is taken for another's (cFS) | Commands that cFS never counted, or that were sent before the first report, take no answer | `commands.rs`: `a_command_the_app_did_not_count_does_not_take_the_answer_of_the_next` |
| A critical command is sent by mistake | The script has to say `critical=True`, and a person has to press and hold | `a_critical_command_is_not_sent_by_mistake` |
| A test leaves the spacecraft in a bad state | `after()` runs however the test ends, also after Stop | `tidying_up_happens_however_the_test_ends` |
| A test cannot be stopped | Stop is looked at while waiting and while calculating | `stop_works_at_any_moment` |
| A script brings the server down | It is a program of its own, with a limit of memory | `a_script_that_crashes_ends_nothing_but_itself` |
| A mistake in a script, or a lost connection, looks like a fault of the spacecraft | Both have results of their own | `a_mistake_in_the_script_is_not_a_fault_of_the_spacecraft`, `a_lost_connection_is_no_verdict_about_the_spacecraft` |
| A report claims more than was shown | Only a run that ended well is called passed, and one without an end is "Not finished". Losses, restarts, commands without completion and runs that cannot be read are named. Commands are judged by the same code as on the screens | `report/tests.rs`: `nothing_that_did_not_pass_is_called_passed`, `what_weakens_a_run_is_said`, `a_requirement_needs_all_its_tests` |
| A text from the spacecraft or a script changes a report, or runs in it | Everything is written as text, and the page may not run or load anything | `report/tests.rs`: `texts_from_a_recording_are_only_texts`; `reports.rs`: `a_report_is_shown_and_cannot_run_anything` |

## Checked against others

`other_side.rs` reads packets that AcubeSAT's PUS code made inside NASA's cFS, and packets of NASA's F´,
and compares the values with those the apps wrote into their logs. Commands are compared with bytes that the app carried out.

## Known gaps

- **Commands sent while recording is stopped are not kept anywhere.** The dialog says so before.
- **Without users, nobody is told apart.** Whoever uses the computer that runs the server can send commands, and
  the recording does not say who it was. Press and hold prevents slips. It is not access control.
- **Whoever can use the account that runs the server can do everything:** read and write the users file, use
  `firstbeep test`, or send packets without the server. Users protect against others, not against that person.
- **The server has no https of its own,** so on an open network a password could be read on its way.
- **Names without sign-in are only typed in.** A device proves with a cookie that it is the same one as before,
  not who holds it. On a network that you do not trust, use https and sign-in.
- **If whoever has control is gone and nobody is at the computer of the server,** nobody can command until one
  of them is back. That is why `--allow-remote-commands` exists.
- **Someone can make a person wait to sign in,** at most 5 minutes at a time, by typing wrong passwords for them. Who
  is signed in already is not affected.
- **What a user started goes on after they are signed out,** such as a runsheet. Any operator can stop it.
- **"Unusual", "Drifting" and "Outlook" are hints,** worked out from the last hours. They raise no event, and a fault that
  was there from the beginning looks usual to them. Only limits raise alarms.
- **The card with the coloured tiles can be removed** from the Bench page. What is out of limits is then still listed
  beside the cards, in the sidebar, and under Events.
- **Link frames are not decoded,** so damage that only a frame check can find is not seen.
- **Damage that changes the APID of a PUS packet** can make it look like one of an app that is not in the
  mission file. It is then marked "Not in mission file", not "Damaged".
- **A packet that was overtaken on its way** keeps its mark on the chart, although it is in the list of packets and is
  not counted as missing any more.
- **A wrong date on board** is shown only in the packet inspector. Values are placed by when they arrived.
- **F´ subsystems can fall silent unnoticed,** unless one of their channels has `period=`. F´ usually sends a
  channel only when it changes, so silence proves nothing.
- **F´ packets that span two datagrams** are not put together. This is off in F´ by default.
- **F´ channels with texts inside a structure** are not read, nor what follows them in the same packet.
  `firstbeep import-fprime` names them.
- **cFS time** is counted from 1980 without leap seconds, which is the usual cFE setting. A
  mission with another epoch would see wrong times.
- **The library behind the screens** does not release some listeners. We work around it in
  `crates/ui/src/state/shared.rs`. Check it again with `measure.sh soak` after every Leptos update.
