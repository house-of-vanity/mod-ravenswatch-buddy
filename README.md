# Ravenswatch Buddy

Ravenswatch Buddy is an experimental SteamOS companion for Ravenswatch. The goal is to recommend talents and magical objects from the choices on screen, taking your current build into account.

## Project status

This branch currently contains a project overview. There is no installable release yet.

An early prototype uses a Ravenswatch Mod Manager (RSMM) Lua mod to collect local hero stats, damage, Dream Shards, item pickup counts and the chapter timer. A separate Python HUD reads snapshots from RSMM and displays them through Gamescope.

Testing with RSMM 6.2.1 on SteamOS confirmed local hero capture. End-to-end HUD visibility still needs verification during a chapter. The prototype counts pickups without identifying individual items. Reading the available choices before selection remains an open question.

## Roadmap

The first Rust milestone is a command-line tool to inspect, record and replay telemetry. Recorded runs will let us develop and test the overlay and build recommendations offline. Lua will continue to handle game integration through RSMM.

A Rust HUD and build recommendations are planned for later milestones. The companion is intended to give advice while leaving every selection to the player.
