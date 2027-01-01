// SPDX-License-Identifier: BSD-2-Clause
//! A dedicated diagnostic channel carrying one compressed scanout per
//! console read. Never mix serial records into this stream.
use super::*;
use flate2::{write::ZlibEncoder, Compression, Decompress, FlushDecompress, Status};
use std::os::unix::net::UnixStream;

const HEADER: &[u8] = b"P6\n1920 1080\n255\n";
const SIZE: usize = HEADER.len() + 1920 * 1080 * 3;
const MAGIC: &[u8] = b"AOS-P6-1\n";
const SALT: usize = 16;

fn pixels(data: &[u8]) -> Result<()> {
    ensure!(
        data.len() == SIZE && data.starts_with(HEADER),
        "expected 1920x1080 binary PPM"
    );
    Ok(())
}

fn packet(data: &[u8]) -> Result<Vec<u8>> {
    pixels(data)?;
    let mut wire = MAGIC.to_vec();
    let mut nonce = [0; SALT];
    File::open("/dev/urandom")?.read_exact(&mut nonce)?;
    wire.extend_from_slice(&nonce);
    let mut encoder = ZlibEncoder::new(wire, Compression::fast());
    encoder.write_all(data)?;
    let bytes = encoder.finish()?;
    ensure!(
        bytes.len() <= SEG as usize,
        "display exceeds one capture segment"
    );
    Ok(bytes)
}

pub(super) fn send(pack: bool) -> Result<()> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(env::var_os("MGMT_PPM").context("MGMT_PPM required")?)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() == SIZE as u64,
        "invalid display input"
    );
    let mut data = Vec::new();
    file.take(SIZE as u64 + 1).read_to_end(&mut data)?;
    let bytes = packet(&data)?;
    if pack {
        let path = PathBuf::from(env::var("MGMT_PACKET")?);
        ensure!(path.is_absolute(), "absolute packet path required");
        Archive::open(path.parent().context("packet directory")?, true)?
            .publish(path.file_name().context("packet filename")?, &bytes)?;
    } else {
        let socket = PathBuf::from(env::var("MGMT_OUT")?).join("channel");
        ensure!(socket.is_absolute());
        let mut stream = UnixStream::connect(socket)?;
        stream.set_write_timeout(Some(std::time::Duration::from_secs(5)))?;
        stream.write_all(&bytes)?;
    }
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::json!({
            "packet_sha256":format!("{:x}",Sha256::digest(&bytes)),
            "ppm_sha256":format!("{:x}",Sha256::digest(&data)), "bytes":bytes.len()
        })
    )?;
    Ok(())
}

fn decode(bytes: &[u8], pin: &str) -> Result<Vec<u8>> {
    ensure!(
        bytes.len() <= SEG as usize
            && bytes.starts_with(MAGIC)
            && format!("{:x}", Sha256::digest(bytes)) == pin,
        "display packet mismatch"
    );
    let input = bytes
        .get(MAGIC.len() + SALT..)
        .context("short display packet")?;
    let mut decoder = Decompress::new(true);
    let mut data = vec![0; SIZE + 1];
    let status = decoder.decompress(input, &mut data, FlushDecompress::Finish)?;
    ensure!(
        status == Status::StreamEnd
            && decoder.total_in() == input.len() as u64
            && decoder.total_out() == SIZE as u64,
        "incomplete or excess display data"
    );
    data.truncate(SIZE);
    pixels(&data)?;
    Ok(data)
}

pub(super) fn extract() -> Result<()> {
    let data = read_frame(Path::new(&env::var("MGMT_ARCHIVE")?))?;
    let frame = parse(&data)?;
    ensure!(
        frame.boot_id == env::var("MGMT_MANAGER")?
            && frame.skipped.unwrap_or(0) == 0
            && (frame.schema != 1 || frame.first() == 0),
        "wrong display boot or lost bytes"
    );
    let bytes = &data[data.len() - frame.length as usize..];
    let ppm = decode(bytes, &env::var("MGMT_DISPLAY_SHA256")?)?;
    let path = PathBuf::from(env::var("MGMT_PPM")?);
    ensure!(path.is_absolute(), "absolute output required");
    Archive::open(path.parent().context("output directory")?, true)?
        .publish(path.file_name().context("output filename")?, &ppm)?;
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::json!({
            "boot_id":frame.boot_id,"ppm_sha256":format!("{:x}",Sha256::digest(&ppm))
        })
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }

    #[test]
    fn display_requires_complete_single_pinned_packet() -> Result<()> {
        let mut ppm = vec![0; SIZE];
        ppm[..HEADER.len()].copy_from_slice(HEADER);
        let wire = packet(&ppm)?;
        let pin = digest(&wire);
        ensure!(decode(&wire, &pin)? == ppm);
        ensure!(decode(&packet(&ppm)?, &pin).is_err());
        for end in [0, MAGIC.len(), MAGIC.len() + SALT, wire.len() - 1] {
            let short = &wire[..end];
            ensure!(decode(short, &digest(short)).is_err());
        }
        let mut longer = wire.clone();
        longer.push(0);
        ensure!(decode(&longer, &digest(&longer)).is_err());
        let mut joined = wire.clone();
        joined.extend_from_slice(&wire);
        ensure!(decode(&joined, &digest(&joined)).is_err());
        let mut changed = wire.clone();
        changed[MAGIC.len() + SALT + 1] ^= 1;
        ensure!(decode(&changed, &pin).is_err());
        ensure!(packet(&ppm[1..]).is_err());
        ppm[0] = b'X';
        ensure!(packet(&ppm).is_err());
        // Even a matching outer digest must not permit over-expansion.
        ppm[..HEADER.len()].copy_from_slice(HEADER);
        ppm.extend_from_slice(&[0; 32]);
        let mut zip = ZlibEncoder::new(wire[..MAGIC.len() + SALT].to_vec(), Compression::fast());
        zip.write_all(&ppm)?;
        let excess = zip.finish()?;
        ensure!(decode(&excess, &digest(&excess)).is_err());
        Ok(())
    }
}
