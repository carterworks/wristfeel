//! Serves build/site on 127.0.0.1.
//!
//! --test-rom also serves the ROM and the movies under /__test, for the browser check. --plain-host sends no
//! isolation headers, like GitHub Pages.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::thread;

use anyhow::{Context, Result, bail, ensure};

const SITE: &str = "build/site";
// Without these two a page gets no SharedArrayBuffer; web/isolate.js adds them on a host that cannot.
const ISOLATION: &str =
    "Cross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Embedder-Policy: require-corp\r\n";

#[derive(Clone, Copy)]
struct Options {
    port: u16,
    test_rom: bool,
    plain_host: bool,
}

fn parse(arguments: &[&str]) -> Result<Options> {
    let mut options = Options {
        port: 8123,
        test_rom: false,
        plain_host: false,
    };
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        match *argument {
            "--port" => {
                let port = arguments
                    .next()
                    .context("--port needs a number, 0 picks a free one")?;
                options.port = port.parse()?;
            }
            "--test-rom" => options.test_rom = true,
            "--plain-host" => options.plain_host = true,
            _ => bail!("unknown option {argument}"),
        }
    }
    Ok(options)
}

fn file_of(url: &str, options: Options) -> Option<PathBuf> {
    let path = Path::new(url.split(['?', '#']).next()?.trim_start_matches('/'));
    if !path
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return None;
    }
    if options.test_rom && path == Path::new("__test/rom") {
        return Some(PathBuf::from("rom/ristar.md"));
    }
    if options.test_rom
        && let Ok(movie) = path.strip_prefix("__test/movie")
    {
        return Some(PathBuf::from(format!("movies/{}.txt", movie.display())));
    }
    let file = Path::new(SITE).join(path);
    Some(if file.is_dir() {
        file.join("index.html")
    } else {
        file
    })
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("wasm") => "application/wasm",
        Some("txt") => "text/plain",
        _ => "application/octet-stream",
    }
}

fn answer(mut stream: TcpStream, options: Options) -> Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let request = lines.next().context("no request")??;
    while !lines.next().context("no end of headers")??.is_empty() {}
    let url = request
        .strip_prefix("GET ")
        .and_then(|rest| rest.split(' ').next());
    let file = url.and_then(|url| file_of(url, options));
    let found = file.and_then(|path| Some((content_type(&path), fs::read(path).ok()?)));
    let (status, kind, body) = match found {
        Some((kind, body)) => ("200 OK", kind, body),
        None => ("404 Not Found", "text/plain", b"not found\n".to_vec()),
    };
    let isolation = if options.plain_host { "" } else { ISOLATION };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{isolation}Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)?;
    Ok(())
}

pub fn run(arguments: &[&str]) -> Result<()> {
    let options = parse(arguments)?;
    ensure!(Path::new(SITE).is_dir(), "run ./dev web-site first");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, options.port))?;
    println!("http://{}", listener.local_addr()?);
    for stream in listener.incoming() {
        let stream = stream?;
        // A browser that goes away in the middle of a file is no reason to stop.
        thread::spawn(move || answer(stream, options).ok());
    }
    Ok(())
}
