---
title: Philosophy
description: The rules behind the design of Dataans and how decisions are made.
---

Dataans follows a few simple rules. They explain why the app has some features and does not have others.

## Worse is better

_Worse is better_ is an approach to software design. It is described in the article [The Rise of Worse is Better](https://www.dreamsongs.com/RiseOfWorseIsBetter.html). It has four parts:

| Part | Meaning |
| --- | --- |
| **Simplicity** | The design must be simple. A simple implementation is more important than a simple interface. |
| **Correctness** | The design must be correct in everything the user can see. Still, it is slightly better to be simple than correct. |
| **Consistency** | The design must not be too inconsistent. It is better to drop a rare case than to make the code complex because of it. |
| **Completeness** | The design should cover the important situations. But completeness can be sacrificed to keep things simple. |

For Dataans, it means that:

- the implementation is straightforward
- common use cases are covered, and rare ones are not
- only wanted and valuable features are added

An example: synchronization starts only when you press a button. There is no background process that watches your data.

## Local first

Your computer is the main place for your data, not a server. All features except synchronization itself work without the internet. The server only helps devices to exchange changes.

Read more: [Local-first approach](../how-it-works/local-first.md).

## The server must not know

You should not have to trust the server, even when it is your own. The app encrypts notes and files before the upload, and the server cannot read them.

Read more: [What the server knows](../how-it-works/server-knowledge.md).

## Who makes the decisions

Dataans has a BDFL, a [benevolent dictator for life](https://en.m.wikipedia.org/wiki/Benevolent_dictator_for_life). This title is given to a leader of an open source project, usually its founder, who has the last word in disputes.

In this project, it is [Pavlo Myroniuk (@TheBestTvarynka)](https://github.com/TheBestTvarynka), the creator of Dataans.

## Your ideas are welcome

- Found a bug or need a feature? Create an [issue](https://github.com/TheBestTvarynka/Dataans/issues/new).
- Want to talk about an idea? Start a [discussion](https://github.com/TheBestTvarynka/Dataans/discussions).
- Want to write code? Read [`CONTRIBUTING.md`](https://github.com/TheBestTvarynka/Dataans/blob/main/CONTRIBUTING.md).
- Want to use AI tools for it? Read the [AI policy](https://github.com/TheBestTvarynka/Dataans/blob/main/AI_POLICY.md) first.

Reasonable and valuable features will be implemented, and bugs will be fixed.
