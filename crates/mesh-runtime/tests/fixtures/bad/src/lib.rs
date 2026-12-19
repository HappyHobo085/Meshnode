use wstd::http::{Body, Error, Request, Response};

#[wstd::http_server]
async fn main(_req: Request<Body>) -> Result<Response<Body>, Error> {
    let entries = std::fs::read_dir(".").map(|d| d.count()).unwrap_or(0);
    Ok(Response::new(Body::from(format!("{entries}\n"))))
}
