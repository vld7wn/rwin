# 0009 — Local Windows file signatures (v0.8.0)

## Contract

A small outlined shield and «Подпись Windows · лок.» are shown below the name of an individual row, never a synthetic group. This indicates **a locally verified on-disk executable** with a Windows signer, not a protected-process flag, runtime attestation, antivirus decision, or permission to terminate. Missing/no badge means unknown or not confirmed, not malware. Existing process control guards remain unchanged.

## Verification

The worker opens a process with `PROCESS_QUERY_LIMITED_INFORMATION`, checks PID + exact creation time and active status, obtains its actual Win32 image path, and opens an existing `.exe` read-only under the actual Windows directory. The normalized path of the open file is checked again; non-local/redirected/unavailable paths are rejected. The file is not shared for writing or deletion during verification. Files over 128 MiB and unsupported file identities are left unknown.

System32-only dynamic loading avoids a mandatory WinTrust/crypt32 import on stripped installations. DLL references owned by RWin are released after each uncached file; Windows or other loaded components may retain their own references. `WinVerifyTrust` must return exactly zero using the Authenticode policy, with no UI and cache-only chain revocation checks (no live revocation retrieval, no disabled-check or test-root flags). The signer certificate CN must be exactly Microsoft Windows or Microsoft Windows Publisher; `CertVerifyCertificateChainPolicy(CERT_CHAIN_POLICY_MICROSOFT_ROOT)` must confirm a Microsoft production/application root public key on the verified signer chain. A mere publisher display string is not sufficient. If the file has no embedded signature, check the first matching registered SHA-256 and then SHA-1 catalog; the catalog member's signature and Microsoft signer are verified, not just hash presence. Invalid/inconclusive embedded verification does not fall back to another signer. Unknown APIs, results, unsupported signatures and stale/missing trust data fail closed. Conservative first-catalog and first-signer selection may omit genuine files.

The process identity and the disk-file identity are separate. A running process may have a modified address space or have been created from an older image. A signature is tied to the file as checked at the recorded time, not live image memory. Short-lived cache entries cannot guarantee immediate detection of file replacement, changes in trust or revocation; a compromised administrator/OS is outside the trust model. No positive indicator is based on name/path alone, and no unsigned file is called a virus.

## Resource budget

One low-priority worker, one outstanding request submitted on a successful normal/eco sampling interval, no verification in the WndProc drawing path. Only current visible individual rows are scheduled, no polling when minimized/disabled. The GUI cache is bounded at 256 PID+creation entries, the file cache at 128 authenticated file identities (volume + 128-bit file ID, size, creation/last-write/change time); both expire after 180 seconds. The GUI never waits for the worker. One already-running request may finish after F9 or minimize; no new work is scheduled while disabled. F9 switches back to compact rows; `--no-signatures` at startup avoids even loading the worker. Windows trust components may increase working set beyond v0.7.0, so CI must measure the actual enabled mode and the user's VM must retest F5.

## References

- https://learn.microsoft.com/windows/win32/api/wintrust/nf-wintrust-winverifytrust
- https://learn.microsoft.com/windows/win32/api/wintrust/ns-wintrust-wintrust_data
- https://learn.microsoft.com/windows/win32/api/wintrust/ns-wintrust-wintrust_catalog_info
- https://learn.microsoft.com/windows/win32/api/mscat/nf-mscat-cryptcatadmincalchashfromfilehandle2
- https://learn.microsoft.com/windows/win32/api/wincrypt/nf-wincrypt-certverifycertificatechainpolicy
