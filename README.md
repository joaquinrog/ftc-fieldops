# <img src="docs/img/logo.svg" width="36" align="absmiddle" alt=""> FTC FieldOps

**The Ready Handoff, on everyone's screen.** When the four stations are ready, the FTAA taps once, and the Head Referee and the FTA see it. FieldOps is an unofficial tool for *FIRST*® Tech Challenge events. It runs on a laptop at your event, not in the cloud.

**[Open the live demo](https://joaquinrog.github.io/ftc-fieldops/)** · [Try it on your laptop](#try-it-on-your-laptop) · [Use it at your event](#use-it-at-your-event) · [Tell us how it went](https://github.com/joaquinrog/ftc-fieldops/issues/new?template=event_report.yml) · [Español](README.es.md)

![The FTAA finishes the last station and taps Handoff to HR; the Head Referee's phone and the FTA's screen change at once](docs/img/en/handoff.gif)

We used it at five regionals in Mexico in the 2026-2027 season.

## One MATCH, step by step

| Step | Who | In FieldOps |
| --- | --- | --- |
| FIELD reset | [Field Supervisor](https://ftc-resources.firstinspires.org/ftc/volunteer/field-supervisor) | Checks off the five steps of the Field Reset Guide (A–E), or all of them with one tap |
| Pre-match setup | FTAA | Checks wires, Hub LEDs, preload and Driver Station at the four stations; reports an ISSUE, with photos |
| **Ready Handoff** | FTAA or [FTA](https://ftc-resources.firstinspires.org/ftc/volunteer/first-technical-advisor) | Along with the agreed signal, one tap: the FIELD is now the Head Referee's |
| MATCH | [Head Referee](https://ftc-resources.firstinspires.org/ftc/volunteer/head-referee) | Sees that the FIELD is theirs, and taps once at the end when teams can collect their robots |
| All event | FTA | Every FIELD on one screen: who has it, what is missing, open ISSUEs and what happened |

| FTAA | Head Referee |
| --- | --- |
| <img src="docs/img/en/ftaa.png" width="300" alt="The FTAA's phone: four stations, BLUE 2 still missing its Driver Station check"> | <img src="docs/img/en/hr.png" width="300" alt="The Head Referee's phone: HR has the FIELD, and the MATCH finished button"> |

The [CSA](https://ftc-resources.firstinspires.org/ftc/volunteer/control-system-advisor) adds notes to the ISSUEs, and a monitor at each FIELD shows its state. Each person signs in with their own QR, in English or Spanish. All the teams in these pictures are fictional.

## How it follows the official guides

The [Field Operations Guide](https://ftc-resources.firstinspires.org/ftc/event/field-ops-guide) (26-27.2, p. 15) calls this *field ownership*. The FTA, or their delegate, owns the FIELD until they give the Head Referee "a clear, unambiguous signal (such as a thumbs-up)": the Ready Handoff. FieldOps does not replace that signal. It records it and shows everyone who owns the FIELD.

| In FieldOps | Comes from |
| --- | --- |
| Who owns each FIELD, the handoff, and asking for the FIELD back | Field Operations Guide, "FTA & Head Referee Workflow" |
| The four checks per station | Field Operations Guide, "Pre-Match Set Up" and "Driver Station Readiness" |
| FIELD reset A–E | [Field Reset Guide](https://ftc-resources.firstinspires.org/ftc/event/field-reset) |
| The 5-minute rest of a team in Qualification (T406), and the FIELD of playoff MATCHES | [Competition Manual](https://ftc-resources.firstinspires.org/ftc/game/manual) |

## New in 0.2.0: where the time of each cycle goes

The FTA's screen splits the cycle into Review, Reset, Entry, Checklist and Start, compares each part with the event's schedule, and says what is still missing. Only the FTA sees it.

![The FTA's screen: the five parts of the cycle, what is missing at each station and an open ISSUE at BLUE 2](docs/img/en/fta.png)

It is rehearsed against FTC Live v8.1.0 and **not used at an event yet**. [How it works](docs/cycle.md).

## What it never does

- **It does not run the event.** It never starts, stops or holds a MATCH, and it is not an interlock.
- **It does not write to FTC Live or Nexus.** Both connections are optional and read-only.
- **It decides nothing official:** not inspection, scores, penalties, ARENA FAULTS or replays.
- **It does not send your records out.** Checklists, ISSUEs and photos stay on your laptop. With Nexus on, it asks Nexus about your event with your API key, and nothing else.
- **If it fails, the event goes on** with your agreed signal, as the guide says.

## Where it fits

| Tool | Use it for | With FieldOps |
| --- | --- | --- |
| FTC Live | Scores, schedule, displays and the official record | FieldOps reads which MATCH is loaded and when it starts and ends |
| FTA Notepad, in FTC Live | Notes on team and MATCH issues | Keep using it. An ISSUE in FieldOps is for getting this MATCH ready |
| [Nexus](https://ftc.nexus) | Queuing and calling teams | FieldOps reads the queue, the schedule and who is missing inspection |

## Try it on your laptop

1. Download the package for your system from the [latest release](https://github.com/joaquinrog/ftc-fieldops/releases/latest) and unpack it.
2. In that folder, run:

   ```sh
   ./fieldops try
   ```

   On Windows it is `.\fieldops.exe try`. The program is not signed: [what to do if your system stops it](docs/install.md#download).
3. Open the links it prints. Try the FTAA and the Head Referee side by side.

It is a simulated event that plays by itself. It listens only on your laptop, and Ctrl+C stops it and deletes its data.

## Use it at your event

Show it first to the Scorekeeper and the Technical Director. To read FTC Live, FieldOps shares the scoring network, and the [FTC Live Setup Guide](https://ftc-resources.firstinspires.org/ftc/event/scoring-setup) asks for a dedicated one. If they prefer not to share it, [use another router](docs/network.md#ask-first).

We run it on the spare laptop, which can also be the FTC Live backup server.

- [Install it and set up your event](docs/install.md)
- [Network, spare laptop, and what to do if the scoring laptop fails](docs/network.md)
- [Connect FTC Live and Nexus](docs/sources.md)
- [Backups and working by hand](docs/operations.md)

## Who makes it

Joaquín Rosales, FTA in Mexico, with what we learned at five regionals. If you try it, [tell us how it went](https://github.com/joaquinrog/ftc-fieldops/issues/new?template=event_report.yml): what helped, what got in the way and what you would change.

You can also [contribute](CONTRIBUTING.md), read [what changed](CHANGELOG.md) or [report a security problem](SECURITY.md). MIT license; see also the [third-party licenses](THIRD_PARTY_LICENSES.md).

*FIRST*®, *FIRST*® Tech Challenge, and FTC® are registered trademarks of *FIRST*® (www.firstinspires.org) which is not overseeing, involved with, or responsible for this activity, product, or service.
