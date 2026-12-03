# recv-server

Receive files from a browser or `curl`.  
The server saves uploads to the destination directory but never lists or serves its contents.  

## Run

On Linux, the binary requires OpenSSL 4 shared libraries in the system loader's search path.  
If you installed OpenSSL 4 outside that path, set `LD_LIBRARY_PATH` to the directory containing `libssl.so.4` and `libcrypto.so.4`.  
The shell's `PATH` selects the `openssl` command, not the shared libraries.  
If an older binary asks for `libssl.so.3`, rebuild or replace it. Do not symlink OpenSSL 4 to that name.  

Run from the directory where you want to receive files:  

```sh
recv-server
```

The server listens on `0.0.0.0:8000` by default, on all IPv4 interfaces.  
Anyone who can connect can upload. Use a trusted network or add `--bind 127.0.0.1` for local access only.  
To upload from the same machine, open `http://127.0.0.1:8000`.  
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

Use Rust and the OpenSSL 4 development files. Cargo rejects builds against other OpenSSL major versions.  
If Cargo does not find your OpenSSL 4 installation, set `OPENSSL_DIR` to its installation prefix.  

```sh
cargo build --locked
```

Run `target/debug/recv-server` or install it with `cargo install --path . --locked`.  
