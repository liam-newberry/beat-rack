# Beat Rack privacy guide

This guide describes the Apple silicon desktop beta, version 0.1.0-beta.4.

## Audio and files

Arming Input opens the selected audio device. Monitor plays incoming audio through the output. Record in Song mode captures takes during playback. Use headphones to avoid feedback. Disarm Input to release it. You can change microphone access in macOS System Settings under Privacy & Security.

Beat Rack saves projects and exports where you choose. Recordings and bounces normally go in ~/Music/Beat Rack/Recordings. The app may save a rescue copy elsewhere if a write fails. Check the status message for the location. Projects can contain local file paths, plugin settings, MIDI data and references to external recordings. Collect Samples copies audio beside the project. Review the contents before sharing.

## Local history

~/Library/Application Support/Beat Rack contains settings, recent paths, favorites, presets, templates, recovery data and up to ten previous saved versions per project path. Unsaved work is periodically autosaved. A clean exit normally clears the recovery file. Damaged recovery files may be retained to help recover your work. The log in ~/Library/Logs/Beat Rack can include paths, device information, error text and crash details. Logs rotate on launch after reaching about 1 MiB.

To clear local history, quit the app and move unwanted files from these folders to Trash. Back up anything important first. Removing a project does not erase its recordings, templates, backups or exported files. Your Mac or cloud storage provider may keep separate copies.

## Network and support

Beat Rack has no account requirement, built-in advertising, automatic project upload or automatic crash reporting. Check for Updates contacts api.github.com for public release metadata when you request it. GitHub receives normal request information such as your IP address and the update check user agent. No project contents are included. Opening online documentation or releases uses your browser. See https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement.

Copy diagnostics puts app and system versions, audio settings, performance counters and project statistics on the clipboard. Nothing is sent by that button. Review logs and screenshots before sharing. Third-party Audio Units run in the app process and may have their own file access, network behavior and privacy policies. Install plugins from trusted sources.

For support, use https://github.com/liam-newberry/beat-rack/issues. Issues are public. Do not attach private music, personal information or unredacted logs.
