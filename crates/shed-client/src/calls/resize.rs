fn resize(&self, name: &str, rows: u16, cols: u16) -> Result<(), Error> {
    let name = name.to_owned();
    unit(
        self,
        Method::Resize,
        &proto::ResizeParams { name, rows, cols },
    )
}
