# M6 Packaging & Auto-Update Plan

## Phase 1: Plan (current)
- [ ] Define packaging targets: Windows (Inno Setup/NSIS), Linux (AppImage)
- [ ] Design full auto-update with download/apply logic
- [ ] Plan additional documentation pages

## Phase 2: Review Plan
- [ ] Review existing update.rs implementation
- [ ] Review existing docs structure
- [ ] Verify workspace compiles before changes

## Phase 3: Implement Code
- [ ] Create Windows packaging script (Inno Setup .iss)
- [ ] Create NSIS installer script (.nsi)
- [ ] Create AppImage build script
- [ ] Implement full auto-update download/apply in update.rs
- [ ] Create additional documentation (extension_guide.md, architecture.md)

## Phase 4: Review Code
- [ ] Review all new scripts and code
- [ ] Verify no syntax/logic errors

## Phase 5: Verify Code
- [ ] Run cargo check --workspace
- [ ] Verify packaging scripts are valid

## Phase 6: Commit & Push
- [ ] Commit all changes
- [ ] Push to master branch