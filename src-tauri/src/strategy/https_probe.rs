//! Windows HTTPS reachability probes compatible with Zapret's standard test.

use std::{
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

const HTTP_11: &[&str] = &["--http1.1"];
const TLS_12: &[&str] = &["--tlsv1.2", "--tls-max", "1.2"];
const TLS_13: &[&str] = &["--tlsv1.3", "--tls-max", "1.3"];

fn curl_args(url: &str, timeout: Duration, profile: &[&str]) -> Vec<String> {
    let seconds = timeout.as_secs_f64().to_string();
    let connect_seconds = timeout
        .min(Duration::from_secs(2))
        .as_secs_f64()
        .to_string();
    let mut args: Vec<String> = [
        "-q",
        "--noproxy",
        "*",
        "--head",
        "--silent",
        "--max-time",
        &seconds,
        "--connect-timeout",
        &connect_seconds,
        "--output",
        if cfg!(windows) { "NUL" } else { "/dev/null" },
        "--write-out",
        "%{http_code}",
    ]
    .iter()
    .map(|arg| (*arg).into())
    .collect();
    args.extend(profile.iter().map(|arg| (*arg).to_string()));
    args.extend(["--".to_string(), url.to_string()]);
    args
}

fn received_http(exit_ok: bool, output: &[u8]) -> bool {
    exit_ok && matches!(output, [b'1'..=b'5', b'0'..=b'9', b'0'..=b'9'])
}

async fn attempt(
    curl: &Path,
    url: &str,
    timeout: Duration,
    profile: &[&str],
) -> Result<u64, String> {
    let mut command = tokio::process::Command::new(curl);
    command
        .args(curl_args(url, timeout, profile))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(crate::proc::CREATE_NO_WINDOW);

    let start = Instant::now();
    let output = tokio::time::timeout(timeout + Duration::from_secs(1), command.output())
        .await
        .map_err(|_| "curl timeout".to_string())?
        .map_err(|error| error.to_string())?;
    if received_http(output.status.success(), &output.stdout) {
        Ok(start.elapsed().as_millis() as u64)
    } else {
        Err(format!("curl exit {:?}", output.status.code()))
    }
}

pub(super) async fn probe(curl: &Path, url: &str, timeout: Duration) -> Result<u64, String> {
    let first_error = match attempt(curl, url, timeout, HTTP_11).await {
        Ok(latency) => return Ok(latency),
        Err(error) => error,
    };
    // Only fall back when the first check cannot confirm connectivity. Both
    // alternatives share one time window, and dropped probes terminate curl.
    let mut tls_12 = std::pin::pin!(attempt(curl, url, timeout, TLS_12));
    let mut tls_13 = std::pin::pin!(attempt(curl, url, timeout, TLS_13));
    let fallback = tokio::select! {
        result = &mut tls_12 => match result { Ok(_) => result, Err(_) => tls_13.await },
        result = &mut tls_13 => match result { Ok(_) => result, Err(_) => tls_12.await },
    };
    fallback.map_err(|error| format!("{first_error}; TLS fallback: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn checks_directly_without_redirects_or_insecure_tls() {
        let args = curl_args(
            "https://example.com:443",
            Duration::from_secs(4),
            &["--http1.1"],
        );
        assert_eq!(args[0], "-q");
        assert!(args.windows(2).any(|p| p[0] == "--noproxy" && p[1] == "*"));
        assert!(args.iter().any(|a| a == "--head"));
        assert!(!args
            .iter()
            .any(|a| matches!(a.as_str(), "-L" | "--location" | "-k" | "--insecure")));
    }

    #[test]
    fn accepts_real_http_responses_not_transport_errors() {
        assert!(received_http(true, b"302"));
        assert!(received_http(true, b"403"));
        assert!(!received_http(true, b"000"));
        assert!(!received_http(false, b"200"));
        assert!(!received_http(true, b"200200"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn tls_12_fallback_can_rescue_a_failed_first_probe() {
        use std::{fs, os::unix::fs::PermissionsExt};
        let path = std::env::temp_dir().join(format!("fn-https-test-{}", std::process::id()));
        fs::write(&path, "#!/bin/sh\ncase \"$*\" in *'--tls-max 1.2'*) printf 204;; *) printf 000; exit 35;; esac\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let recovered = probe(&path, "https://example.com", Duration::from_secs(1)).await;
        fs::remove_file(path).unwrap();
        assert!(recovered.is_ok());
    }
}
