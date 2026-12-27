---
title: Groups
description: Create, join, leave, delete and color sync device groups.
---

A **sync device group** is a set of spaces that some of your devices share. Every space belongs to one group.

Groups let you decide which device has which data. For example:

* The group `personal` is on your laptop and on your home computer.
* The group `work` is on your laptop and on your work computer.

The laptop has both groups. The work computer never gets your personal notes.

```mermaid
flowchart LR
  subgraph personal
    P[Personal spaces]
  end
  subgraph work
    W[Work spaces]
  end
  Home[Home computer] --- P
  Laptop --- P
  Laptop --- W
  Office[Work computer] --- W
```

You need at least one group, even if you have one device and never synchronize. The app cannot create a space without a group.

## Open the groups list

1. Click **Options** or press `Ctrl+,`. The app info window opens.
2. Select **Groups**.

![The Groups section with three groups](../../../assets/app/groups.png)

Click a group name to see its spaces. Click a space name to open this space in the main window.

## Create a group

1. Click **Create group**.
2. Enter the **Name**. The name must be unique on this device.
3. Enter the **Password** and repeat it in **Confirm password**.
4. Click **Create**.

The app derives an encryption key from the password. This is slow on purpose, so wait a little.

You do not need the internet to create a group. The group appears on the sync server when you synchronize it for the first time.

> [!WARNING]
> The group name and the password are permanent. You cannot change them later. Nobody can recover the password. Save it in a password manager: you need it to add other devices to the group.

The app does not store the password. It stores only the key, and only on your device. The password and the key are never sent to the sync server. Read more in [Encryption](../how-it-works/encryption.md).

## Join a group

Join a group to get its data on another device.

Before you start:

* The group must already be synchronized from the first device. Otherwise, the sync server does not know about it.
* You must be [signed in](./synchronization.md#sign-in) on this device. The **Join group** button is disabled until you sign in.

Then:

1. Click **Join group**.
2. Enter the same **Name** and **Password** that you used when you created the group.
3. Click **Join**.

![The form for joining a group](../../../assets/app/join-group.png)

The app joins the group and downloads its data at once. If this first synchronization fails, the device is still in the group. Synchronize it again later.

| Message | What it means |
| --- | --- |
| "invalid group name or password" | Check both fields. Also check that the first device has synchronized the group. |
| "A group with this name already exists on this device." | Look at the groups list. If this device has already joined the group, there is nothing to do. If it is a different local group, see [the same name on two devices](#the-same-name-on-two-devices). |

## Change the group color

The color helps you to see which group a space belongs to.

1. Click the color box next to the group.
2. Pick a color and close the color picker.

The color is saved when the picker closes. It is synchronized like other data, so all devices in the group get it. You can set the color only after the group is created.

## Leave a group

Leave a group when this device does not need its data anymore.

1. Synchronize the group first. Changes that are not synchronized will be lost.
2. Click **Leave**.
3. Type the [confirm phrase](./deleting-and-purging.md#the-confirm-phrase) and click **Confirm**.

All spaces, notes and files of the group are removed from this device. The data on the sync server and on other devices does not change. You can join the group again with the same name and password.

> [!WARNING]
> If you never synchronized the group, this device has the only copy. After you leave such a group, the data is gone.

## Delete a group

Delete a group when nobody needs its data anymore.

1. Sign in to the sync server. The app needs it to delete the group.
2. Click **Delete**.
3. Type the confirm phrase and click **Confirm**.

The app first deletes the group on the sync server and then on this device. If the server request fails, the app keeps the local data. You can try again later.

Other devices keep their local copy of the group. But they cannot synchronize it: they get the error "the group is deleted on the sync server". On such a device, copy what you need and then leave the group.

## The same name on two devices

You may create two different groups with the same name on two devices. They are still two different groups, even if the password is the same. The first one that you synchronize takes the name on the server. The second one fails with this error:

> the sync server has another group with the same name: the group must be renamed

The app cannot rename a group. If you hit this error:

1. On the second device, create a new group with another name.
2. Copy the notes that you need to spaces in the new group.
3. Leave the group that cannot be synchronized.
4. Join the first group if you also want its data on this device.

To avoid this, create a group on one device only. On other devices, use **Join group**.

## Good to know

* You cannot move a space to another group.
* The app does not show which devices are in the group. The sync server does not track them.
* Every group has its own encryption key. The password of one group does not open another group.
