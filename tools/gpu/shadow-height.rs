//! Frame-by-frame clearance of swimmer 1 above the triangle directly below
//! its centre. The csv prefix contains only numeric fields and fixed labels.
fn main() {
    println!("tick,x,y,z,bed_y,above_bed_mm");
    for line in std::io::stdin().lines().map(Result::unwrap) {
        let mut it = line.split(',');
        let tick = it.next().unwrap();
        if it.next() != Some("swimmer-1") {
            continue;
        }
        it.next();
        let mut num = || it.next().unwrap().parse::<f32>().unwrap();
        let (x, y, z) = (num(), num(), num());
        let bed = igarape::street::height(x, z);
        println!("{tick},{x},{y},{z},{bed},{:.3}", 1000. * (y - bed));
    }
}
