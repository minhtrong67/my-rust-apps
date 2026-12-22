## Download & Verification
- **Installer:** `rust-note_1.0.0_x64-setup.exe`
  SHA-256: `7259C37A4F7D6C329744395532A1734F6412861C76E90AB4714B7A3F5A59E935`
- **Portable (no installation):** `rust-note_1.0.0_x64-portable.exe`
  SHA-256: `30A875F635A0E18B4B3E0B6EFBC336BDE345C7D7520B506F4192D3D3C678D578`

## Note
- Both files are unsigned, so Windows SmartScreen may warn you.
- Microsoft Defender may flag the **installer** as `Trojan:Win32/Wacatac.B!ml`. This is a machine-learning detection that we believe is a false positive. If you're unsure, use the portable build or build from source.

Verify a download in PowerShell:
```powershell
Get-FileHash .\rust-note_1.0.0_x64-portable.exe -Algorithm SHA256
```
