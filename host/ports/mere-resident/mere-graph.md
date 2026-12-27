# Browse and share a mere in Djinn

A reservoir holds a persona’s meres. Each mere can contain several saved graph
sessions. To see what you’ve saved, choose **Mere** in the app’s title bar.
This opens Djinn’s read-only window. The app tells Djinn which pane you were
using; it doesn’t receive the records or access lists you browse there.

## Find a saved record

Choose **Open full Mere view** to browse the focused pane’s mere. If the pane
says **No active mere**, choose **Browse meres** and pick one from the catalog.

A session opens arranged the way it was last saved, when it has a saved
arrangement. The layout menu also offers Spectral, Grid and Spiral. Djinn
doesn’t save a layout you pick here.

The omnibar shows the mere and session you’re in. Type a title or a value from
a saved record, then choose how far to look:

| What you do | Where Djinn looks | Who receives your query |
| --- | --- | --- |
| Type in the omnibar | The graph on screen | It stays on this device. |
| Choose **All accessible sources** | Readable meres and replica copies already on this device | It stays on this device. |
| Choose **Search** followed by a reservoir’s name | Only the meres that reservoir has invited you to read | That reservoir receives the query. |

Select a result to open the record in its own graph. **Back** returns to your
previous record, zoom and position. **Forward** revisits the result. Use the
compass’s **Up** arrow to see the mere’s sessions as graph nodes. To bring the
whole graph back into view, choose **☰ → Fit graph**.

**Open in Turnstone** is separate. It opens the same session and selected record
only if Turnstone already has access and can resolve that record locally.
Browsing in Djinn or accepting a search invitation does not grant Turnstone access.

## Invite someone to search one mere

Remote search is off by default. Pairing devices does not grant access to a mere.
An invitation is read-only, names one mere and one reader’s persona, and lasts
seven days. It covers the mere’s saved sessions, not just the session on screen.

1. **Reader:** Open **☰ → Search invitations → Save my search contact**. Send
   the saved `mere-search-contact.json` to the owner. You can also reach
   **Search invitations** from **Browse meres** if you have no graph open.
2. **Owner:** Open the local mere you want to share. Under **☰ → Search invitations**,
   choose **Offer read-only remote search**, then **Invite a reader for 7 days…**.
   Select the reader’s contact file, save `mere-search-invitation.json`, and
   send that file back to the reader. To share a second mere, issue a separate
   invitation from that mere.
3. **Reader:** Under **Search invitations**, choose **Add a search invitation**
   and select the returned file. Importing it does not contact the owner.
   Type in the omnibar and choose **Search** for that reservoir, or open the
   invited mere directly from **Browse meres**.

## Check or stop access

The compact Mere panel shows **apps with access to this mere** and, when a
graph is focused, **people with co-op access to that graph**. To see or
withdraw the remote search invitations you issued, use **Search invitations**
instead.

Choose **Withdraw invitation** for the mere and reader to end that invitation.
Choose **Stop offering remote search** to pause the whole reservoir. Turning
it back on lets readers use invitations that are still valid. If an invited
graph won’t open, the owner’s Djinn must be reachable, the vault unlocked,
and the invitation current. An expired or withdrawn invitation needs replacing.
