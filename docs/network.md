# Network and spare laptop

Which network to use, which laptop, and what to do if the scoring laptop fails. [Leer en español](network.es.md).

## Ask first

The phones and tablets have to reach the laptop that runs FieldOps. At our events that was the scoring network, and the [FTC Live Setup Guide](https://ftc-resources.firstinspires.org/ftc/event/scoring-setup) (26-27.1, p. 5) asks for a network "not shared with other users or applications". A separate router is what fits the guide. To use the scoring network, show FieldOps to the Scorekeeper and the Technical Director before the event, and do what they decide:

- **They agree to share it:** follow this page. FieldOps keeps one connection open to listen to FTC Live, and asks it for the MATCH that is loaded, for its time and the next one's, and for the active MATCHES when it connects: never more than 30 requests every 5 minutes. It never writes to it.
- **They prefer not to, or there is any doubt:** use another router for FieldOps and its phones, and leave FTC Live off in `sources.json`. Everything works by hand except the [pace of the cycle](cycle.md).

Keep FieldOps off public networks, the venue's Wi-Fi and the Internet.

## Use the spare laptop

Do not run FieldOps on the scoring laptop. The [Tournament Guide](https://ftc-resources.firstinspires.org/ftc/event/tournament-guide) (26-27.1, p. 65) recommends "spare laptops where possible", and that laptop can do two jobs: keep the FTC Live backup and run FieldOps.

FTC Live has its own backup server. The Scorekeeper sets it up, with the same version on both laptops. In v8.1.0 it goes like this:

1. **Spare laptop:** in FTC Live, open **Manage Server → Advanced Management** and choose **Become Replica**. It shows a replication password.
2. **Scoring laptop:** on the same page, choose **Add remote server**, type the address of the spare laptop and then that password. The page shows when it was last backed up.
3. **FieldOps**, on the spare laptop: [install it](install.md) and set `base_url` in [`sources.json`](sources.md) to the address of the **scoring** laptop. A replica does not open its events or its API until it takes over.

## If the scoring laptop fails

Changing servers is up to the Scorekeeper. FieldOps does not do it or need it: reset, checks, ISSUEs and handoff go on by hand with everything already recorded, and after 30 seconds without a message the FTA sees that FTC Live has no data.

1. Make sure the scoring laptop is really off. FTC Live warns that **Become Primary** "should only be done if the current primary server is now offline".
2. On the spare laptop, choose **Become Primary**.
3. **Check the last score before going on.** In our rehearsal, FTC Live sent the copy before the score that had just been committed was in it. The last committed MATCH came back as unplayed, three times out of three. If it is missing, enter it again in FTC Live.
4. Open the displays and the referees' tablets at the new address.
5. Between MATCHES, change `base_url` to the address of the spare laptop, restart FieldOps and load the MATCH again in FTC Live. FieldOps keeps its checklists, and its own address does not change.
6. If the first laptop comes back, it does not go back to work by itself: one of the two has to be the replica. Becoming a replica again creates a new password.

We rehearsed this on January 1, 2027 with two FTC Live v8.1.0 on one computer, on an isolated network. We have not done it in the middle of a real event, or with other versions.

## Address and firewall

We recommend a fixed IP outside the DHCP range, arranged with the LAN administrator. Connect the laptop by Ethernet when possible. If the address changes, make the cards again. Restrict the firewall rule for port 8765 to the event LAN interface.

FieldOps listens only on the IP of that address. It uses HTTP, without encryption, so that nobody has to install a certificate on each phone ([ADR-002](adr/ADR-002-lan-http-qr.md)): that is why the network has to be isolated. Keys can be revoked at any time.
