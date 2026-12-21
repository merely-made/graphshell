# scenery

The shared view of the Scenograph scene engine. Given a placed scene, it will
own the camera, viewport fitting, culling, representation choice, label
placement, picking and the conversion of standard marks to paint, so that a
host can display and move through a scene without constructing a graph.

This release holds the name and contains no API yet. The scene contracts it
presents are [`sceno`](https://crates.io/crates/sceno) and
[`scenotime`](https://crates.io/crates/scenotime). Development is in
<https://github.com/merely-made/graphshell>.
