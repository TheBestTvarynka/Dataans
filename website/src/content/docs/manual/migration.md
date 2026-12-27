---
title: Migrate old data
description: Move spaces from older versions of Dataans into groups.
---

Older versions of Dataans had no [groups](./groups.md). Now every space must belong to a group. So, the app asks you to move your old spaces into groups once.

If you started with a version that already has groups, you can skip this page.

The **Data migration** window opens when the app finds old data. It opens on every start until the migration is done.

## Before you update the app

1. Synchronize all devices with the **old** version of the app.
2. Update the sync server if you run your own.
3. Update the app on **one** device. Choose the device that has all your data.

> [!WARNING]
> Migrate the data on one device only. If you migrate the same spaces on two devices, you get two different copies, and they conflict with each other.

## On the first device

The window lists your old spaces with the number of notes and files. Every space needs an action:

| Action | What happens |
| --- | --- |
| **Move to the group** | The space moves to an existing group |
| **Move to a new group** | You create a group, and the space moves there |
| **Delete permanently** | The space, its notes and its files are erased |

1. Select one or more spaces. Use **Select all** to select everything.
2. Choose an action. The spaces move to the **Chosen actions** list.
3. Click **Change** if you want to choose another action for a space.
4. Repeat until no space is left without an action.
5. Click **Start migration** and confirm.

If you delete at least one space, you must also type the [confirm phrase](./deleting-and-purging.md#the-confirm-phrase).

Spaces that you deleted in the old version are in the list too. They have the **deleted** badge. You can erase them or move them to a group with everything else.

When every space has an action, the window also shows the number of old files that no space uses. The migration deletes them.

### While the migration runs

The migration has two steps: first it moves the files, then it converts the history. Do not turn off the app. You can close the window, and the migration will continue.

If the app stops in the middle, start it again and click **Continue migration**. You cannot change the chosen actions after the migration has started.

### After the migration

If you are signed in, the app uploads the new groups to the sync server. If not, [sign in and synchronize](./synchronization.md) yourself.

The migration works without the internet. Some files may be missing on this device. The app downloads them from the sync server during the next synchronization.

## On other devices

Do this only after the first device has finished the migration and the synchronization:

1. Update the app.
2. In the **Data migration** window, select all old spaces and choose **Delete permanently**. The first device already has this data.
3. Start the migration and confirm it.
4. Sign in and [join the groups](./groups.md#join-a-group) that you created on the first device.

> [!WARNING]
> Before you delete the old spaces, check on the first device that all your notes are there.

If you see the error "space '…' is already migrated on another device", choose **Delete permanently** for this space.

## The backup

Before the first change, the app saves a copy of the old database to `backups/dataans.before-groups.sqlite` in the [data folder](./data-and-backups.md). The copy contains notes and spaces, but not files.

The app never deletes this copy. It is not encrypted. Remove it when you are sure that you do not need it.

The technical details are in [How migration works](../how-it-works/migration.md).
