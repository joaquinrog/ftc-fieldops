# ADR-005 · One simulated event for the command and the web page

Date: January 1, 2027 · Status: accepted (the project's FTA, v0.2.0 plan)

## Context
Trying FieldOps took Python, copying a long key and a second command, and ended in an empty event. An FTA who hears about it from someone else will not get past that.

## Decision
- **One simulator** (`src/simulate.rs`) plays an event with fictional teams. It decides what happens next from the state of the event, not from a script with fixed times, so the visitor can do any step first.
- **Two places to run it:** `fieldops try`, with the real server and store on `127.0.0.1`; and a web page, with the same rules compiled to WebAssembly and the real interface.
- **The web page has no server.** It is a folder of static files. It sends nothing, saves nothing and has no analytics; each visitor has their own event.
- **A role that someone uses is theirs for a minute.** The simulator plays the others.
- **It never mixes with a real event.** The simulator starts only with `try`, in a temporary folder that it deletes at the end. `real` and `demo` do not load it. Everything says DEMO.

## Consequences
- A change in the rules reaches the demo by itself; a change in the API has to be made in the server and in `demo/`.
- The MATCH lasts 45 seconds in the demo, so its times are not those of an event.
- Photos, QR codes, backups and new people need the server: the web page says so.
