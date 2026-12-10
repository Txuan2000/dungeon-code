# M6: Beta Release

## Overview
Beta release phase for dng-code, focusing on packaged binaries, auto-update mechanism, and comprehensive documentation.

## Completed in M6

### 1. Packaged Binaries
- [ ] Windows: Inno Setup/NSIS installer build script
- [ ] macOS: Notarized .app bundle
- [ ] Linux: AppImage/Flatpak support

### 2. Auto-Update Mechanism
- [x] Update check stub implemented in `crates/app/src/update.rs`
- [ ] Release information structure (`ReleaseInfo`)
- [ ] Download and apply update logic
- [ ] Current version reporting

### 3. Documentation
- [x] This M6 overview document
- [ ] User guide
- [ ] Extension authoring guide
- [ ] Contributing guide

## Next Steps
1. Implement full auto-update mechanism with remote release checking
2. Create packaging scripts for all target platforms
3. Set up GitHub Actions release workflow
4. Write user and contributor documentation