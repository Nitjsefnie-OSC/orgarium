# Agents

Follow CONTRIBUTING.org.

- Write each commit message as one line.
- Leave out co-author lines and notes about the tools that helped, in commits, pull requests, and issues.

## Hard rules

The ownership map in `docs/architecture.org` names one owner for each concept. Where it marks "Today", the code still breaks one of these rules; don't add another such place.

- Before adding a concept, a mechanism, or a place that decides something, find its owner in the map and use it. A new owner, or a change to who owns or derives what, changes the map first.
- A change reaches its readers from its owner, by an event or a snapshot they read, never by a call placed by hand.
- The UI thread never calls the disk. File calls go through `runtime` on the `blocking` pool.
- No `Mutex` and no thread of our own: a service is a GPUI task that owns its state.
- Data that can be partial is never used as complete: a reader that needs the whole notebook waits for it or says it is still reading.
- A change to ownership, threads, data flow, lifecycles, or partial data starts with a design note in `docs/design/`, reviewed and signed off before code.
