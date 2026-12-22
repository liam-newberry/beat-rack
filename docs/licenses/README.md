# Workspace license sources

Some crates publish metadata without their shared repository license. These files were retrieved from the repositories at the revisions listed in Cargo's .cargo_vcs_info.json.

- [objc2 MIT](https://github.com/madsmtm/objc2/blob/5237cbf081d04ef75a1f6a207b4018e7c1ae7438/LICENSE.txt) also matches the workspace text at 4fc083f1 and e282618b. The MIT attribution names Steven Sheldon, who also authored dispatch 0.2.0. That package declares MIT without shipping its own license file.
- [objc2 workspace terms](https://github.com/madsmtm/objc2/blob/7b1abfd750a2cacaea71d6a56ecfb83cb7de560b/LICENSE.md) also cover licensing context for generated bindings. Review Apple SDK terms separately before distribution.
- [midly Unlicense](https://github.com/negamartin/midly/blob/816cb2a585b4d5d1fd7aeb0cb35668f21dc00869/LICENSE).

The inventory includes build tools, so it can include more components than the installed binary. Identical text is grouped. The script preserves original third-party wording.
