# Audio review app: storage and hosting

## Recommendation

Provide shared storage and playback through your app.
Keep original files on each user's preferred storage.
Upload review copies to private cloud storage.

Use one cloud provider where practical.
Clients see one website and use one login.

## How it works

| Step | Action |
| --- | --- |
| 1 | The editor uploads the locked reference video once. |
| 2 | Composers and editors add audio tracks at a start timecode. |
| 3 | The player synchronizes the selected tracks with the video. |
| 4 | Reviewers leave comments on the shared timeline. |
| 5 | A revision uploads only the changed audio track. |

Set the project frame rate, timecode format, and starting timecode.
Keep older audio versions for comparison.
There is no need to export the video again for each music revision.

## Cloud components

| Component | Purpose |
| --- | --- |
| Web hosting | Serves the interface clients open. |
| Authentication | Handles client login. |
| Backend | Checks permissions and authorizes file access. |
| Database | Stores projects, users, timecodes, versions, and comments. |
| File storage | Holds and delivers video and audio files. |
| Optional processing | Creates review videos and audio waveforms. |

The database stores file references. The media stays in file storage.
The backend gives authorized users temporary upload and playback links.
The browser transfers media directly to and from storage.

These can be separate services within one cloud account.
You do not install a server inside file storage.
A managed backend can avoid the need to maintain a server yourself.
An admin area lets you manage clients and projects.

## Connecting existing storage

| Source | Suggested approach |
| --- | --- |
| Local drive | Select or drag files into the app. |
| Home NAS | Upload from a mounted NAS. Add a sync helper later. |
| Dropbox | Add an import option that copies selected files. |

Remote playback then uses your shared review storage.
It does not depend on a user's computer or NAS staying online.

## Indicative costs

Cloudflare R2 is a starting option for media storage.
Standard storage costs $0.015 per GB per month.
Direct outbound transfer has no bandwidth charge.
Request charges and other services are separate.

| Media stored | Approximate monthly storage cost |
| --- | --- |
| 50 GB | $0.75 |
| 100 GB | $1.50 |
| 500 GB | $7.50 |
| 1,000 GB | $15.00 |

Prices are in USD, before taxes and free allowances.
A small pilot could budget $20–$60 per month for infrastructure.
This is a planning estimate, not a quote.
It assumes modest usage and little video conversion.
Development, support, and separate backups are excluded.

Source: [Cloudflare R2 pricing](https://developers.cloudflare.com/r2/pricing/).
Prices checked on 23 October 2026.

## Playback capacity

Full HD bandwidth depends on the file's bitrate.
At 8 Mbps, one video stream transfers about 3.6 GB per hour.
Separate audio adds more traffic.

| Simultaneous viewers | Required video delivery at 8 Mbps each |
| --- | --- |
| 5 | 40 Mbps |
| 10 | 80 Mbps |
| 25 | 200 Mbps |

Dropbox does not publish a guaranteed simultaneous viewer count.
Its shared-link traffic allowances are daily limits, not speed guarantees.

Use compressed reference video, partial loading, and buffering.
Test simultaneous playback and seeking with representative files.
Keep audio and video synchronized with a shared playback clock.

Sources: [Dropbox API performance](https://docs.dropboxapi.com/dropbox-api/docs/performance)
and [Dropbox sharing limits](https://help.dropbox.com/share/banned-links).
