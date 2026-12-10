# recv-server

Receive files from a browser or `curl`.  
The server saves uploads to the destination directory but never lists or serves its contents.  

## Run

Non-Windows builds include vendored OpenSSL and do not require system OpenSSL libraries.  
Windows builds use an installed OpenSSL development package.  
If an older binary asks for `libssl.so.3` or `libssl.so.4`, rebuild or replace it.  

Run from the directory where you want to receive files:  

```sh
recv-server
```

The server listens on `0.0.0.0:8000` by default, on all IPv4 interfaces.  
Anyone who can connect can upload. Use a trusted network or add `--bind 127.0.0.1` for local access only.  
To upload from the same machine, open `http://127.0.0.1:8000`.  
Select one or more files. Files upload one at a time; the bar below Upload tracks the current file.
Completion requires confirmation from the server. If an upload fails, the batch stops and
the failed and remaining files stay selected for retry. Already received files are not resent.
Use `--directory` to select another existing directory.  
The server does not limit file size by default.  
Set `--max-bytes <BYTES>` to limit each file.  
Without a limit, large uploads can fill the destination disk.  

## Enable HTTPS

```sh
recv-server 8000 --https --bind 127.0.0.1
```

Open `https://127.0.0.1:8000`. The server prints the path to its public certificate.  
Trust that certificate on the client before connecting. Browsers do not trust it automatically.  
The server generates a new self-signed certificate at each start. It is valid for one day.  
For a remote client, set `--bind` to the local hostname or IP address the client will use.  
The default wildcard certificate covers `0.0.0.0`, `127.0.0.1`, and `localhost`, not the server's LAN IP address.  
HTTPS encrypts the connection but does not restrict who can upload.  

## Upload with curl

```sh
curl -fsS --cacert /path/to/printed-certificate.pem \
  --header 'X-Filename: example.bin' \
  --data-binary @example.bin https://127.0.0.1:8000/upload
```

Send the raw file as the request body. Specify its basename in `X-Filename`.  
Percent-encode names with non-ASCII characters, spaces, or a literal `%`.  
The server rejects duplicate names instead of overwriting files.  

## Build from source

On non-Windows platforms, use Rust, a C compiler, Perl, and make.  
Cargo builds and statically links vendored OpenSSL on those platforms.  
Windows uses installed OpenSSL headers and libraries instead of building OpenSSL from source.  

```sh
cargo build --locked
```

Run `target/debug/receiver-server` or install it with `cargo install --path . --locked`.  

### Windows MSVC

Install Visual Studio Build Tools with the C++ workload and Windows SDK.  
For automatic OpenSSL discovery without environment variables, install [vcpkg](https://learn.microsoft.com/vcpkg/get_started/get-started) outside the repository and run these commands from its directory:  

```powershell
.\vcpkg.exe install openssl:x64-windows-static-md
.\vcpkg.exe integrate install
```

Open Developer PowerShell for Visual Studio in the repository directory and build:  

```powershell
cargo build --locked --target x86_64-pc-windows-msvc
```

The executable is `target\x86_64-pc-windows-msvc\debug\receiver-server.exe`.  
The default Windows build does not require `OPENSSL_NO_VENDOR`, `OPENSSL_DIR`, or Perl.  
The vcpkg package above links OpenSSL statically; shared-library installations require their matching DLLs at runtime.  
