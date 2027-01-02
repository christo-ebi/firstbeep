# Ideas

Things that could be done and are not decided. An idea says what it would bring, what it costs, and what has to
be decided first. Once it is done, it leaves this file.

## Cards and charts that look back for days

**What:** cards and charts reach back 4 hours, which is what the browser keeps. A drift over days, or a comparison with
last week's test, would have to come from the recordings.

**Cost:** the server would read a recording, thin it out, and send only the curve. The cards would need to say that they
are still loading.

**To decide first:** which cards need it. "Same command again", "Slow drift" and "Orbit on orbit" would gain most.

## Save a chart

**What:** a chart as a picture, its values as a table, or both in the test report.

**Cost:** small for the picture and the values. The report is a page without scripts, so the chart has to be drawn for it
once more.

**To decide first:** whether the report is wanted, or only the files.

## Whole test scripts in the demo

**What:** the public demo carries out the steps of a script one by one. Loops and calculations need the program that
runs scripts on a real server, and that one waits while it works, which a web page cannot.

**Cost:** the demo would load about three times as much, and the interpreter would have to stop and go on between
two steps.

**To decide first:** whether visitors miss it. The scripts of the demo mission do without.
