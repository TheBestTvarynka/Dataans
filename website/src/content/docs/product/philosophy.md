---
title: Philosophy
description: The rules behind the design of Dataans and how decisions are made.
---

## Worse is better

Did you hear about [the _worse-is-better_ philosophy](https://www.dreamsongs.com/RiseOfWorseIsBetter.html)? If not, I encourage you to read [The Rise of Worse is Better](https://www.dreamsongs.com/RiseOfWorseIsBetter.html) article.

TL;DR:

| Principle | Meaning |
|-|-|
| Simplicity | The design must be simple, both in implementation and interface. It is more important for the implementation to be simple than the interface. |
| Correctness | The design must be correct in all observable aspects. It is slightly better to be simple than correct. |
| Consistency | The design must not be overly inconsistent. Consistency can be sacrificed for simplicity in some cases, but it is better to drop those parts of the design that deal with less common circumstances than to introduce either implementational complexity or inconsistency. |
| Completeness | The design must cover as many important situations as is practical. All reasonably expected cases should be covered. Completeness can be sacrificed in favor of any other quality. Consistency can be sacrificed to achieve completeness if simplicity is retained. |

🤔 What does it mean for the app? It means that the implementation is always _straightforward_, only _common use cases_ are covered, and only _wanted and valuable features_ are implemented.

## Local (offline) first

From its very fist days, the Dataans application follows a local first approach.
The user do not need to have Internet connectivity or an accound to work in the application.
If the user do not need data synchronization between devices, Internet connectivity is not needed at all.

## BDFL

Did you hear about [BDFL](https://en.m.wikipedia.org/wiki/Benevolent_dictator_for_life)?

TL;DR:

> **Benevolent dictator for life (BDFL)** is a title given to a small number of open-source software development leaders, typically project founders who retain the final say in disputes or arguments within the community.

For the Dataans project, the BDFL is [@TheBestTvarynka (Pavlo Myroniuk)](https://github.com/TheBestTvarynka), the original creator of Dataans.

## Contributions are welcomed

Feel free to contribute.
Contributions are very welcomed 😊.

If you want to implement a missing/wanting feature, then create an issue, discuss it with maintainer(s), get approval, and start working on it.

If you want to fix a bug, then create an issue, discuss possible solutions with maintainer(s), get approval, and start fixing it.

If you don't know what to implement, then you can browse [existing issues](https://github.com/TheBestTvarynka/Dataans/issues?q=sort%3Aupdated-desc+is%3Aissue+is%3Aopen) or ask for help in [the discussions](https://github.com/TheBestTvarynka/Dataans/discussions).
We always have something to do 😜.

Read more in [`CONTRIBUTING.md`](https://github.com/TheBestTvarynka/Dataans/blob/main/CONTRIBUTING.md).
