# Tags and scenes

Tags group elements, and scenes walk through them while viewing: each scene shows its tags' elements and draws the rest faint. Viewing opens on the last scene, and Play steps through them from the first. For a diagram told in stages, such as phases or the steps of a journey:

1. Add a scene for each stage with `update_diagram_details`' `scenes`, each `{"name": "Explore"}` with no `tags`: each gets a tag of its own, named after it. `scenes` replaces the whole list, so give the ones already there too, with their ids.
2. Put each stage's elements in its tag with `edit_diagram`'s `update_element` and `tags`. Elements in no tag show in every scene, so leave out what every stage shares, such as the system they're all about.
3. Add a last scene that shows every tag, named after the whole diagram, so viewing opens on all of it and playing builds up to it.

`get_diagram`'s diagram lists the tags and scenes, with the tags each scene shows; each element lists the tags it's in. A tag or scene is named by its name or id.

On a sequence diagram, tags hold messages, not participants, which always show: give the messages `tags` with `add_connection` or `update_connection`. For a flow told a message at a time, give each message a tag, and add a scene per message that shows its tag and those before it.
