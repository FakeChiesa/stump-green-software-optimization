#!/usr/bin/env python3
import math
import sys
from pathlib import Path


def add_object(objects, obj_id, body):
    objects[obj_id] = body.encode("ascii")


def build_page_tree(objects, page_ids, fanout):
    current = page_ids[:]
    next_obj_id = max(page_ids) + 1

    while len(current) > 1:
        next_level = []

        for i in range(0, len(current), fanout):
            children = current[i:i + fanout]
            obj_id = next_obj_id
            next_obj_id += 1

            kids = " ".join(f"{child} 0 R" for child in children)
            body = (
                f"<< /Type /Pages "
                f"/Kids [{kids}] "
                f"/Count {len(children)} >>"
            )

            add_object(objects, obj_id, body)
            next_level.append(obj_id)

        current = next_level

    return current[0], next_obj_id


def create_pdf(out_path, num_pages, fanout):
    objects = {}

    font_id = 1
    content_id = 2

    add_object(
        objects,
        font_id,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    )

    content_stream = (
        "BT\n"
        "/F1 24 Tf\n"
        "72 720 Td\n"
        "(Synthetic benchmark PDF page) Tj\n"
        "ET\n"
    )
    add_object(
        objects,
        content_id,
        f"<< /Length {len(content_stream)} >>\n"
        f"stream\n{content_stream}endstream",
    )

    page_ids = []
    next_obj_id = 3

    for page_num in range(num_pages):
        page_id = next_obj_id
        next_obj_id += 1
        page_ids.append(page_id)

        body = (
            "<< /Type /Page "
            "/MediaBox [0 0 595 842] "
            f"/Contents {content_id} 0 R "
            f"/Resources << /Font << /F1 {font_id} 0 R >> >> "
            ">>"
        )
        add_object(objects, page_id, body)

    root_pages_id, next_obj_id = build_page_tree(objects, page_ids, fanout)

    catalog_id = next_obj_id
    add_object(
        objects,
        catalog_id,
        f"<< /Type /Catalog /Pages {root_pages_id} 0 R >>",
    )

    pdf = bytearray()
    pdf.extend(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")

    offsets = {}

    for obj_id in range(1, catalog_id + 1):
        if obj_id not in objects:
            continue

        offsets[obj_id] = len(pdf)
        pdf.extend(f"{obj_id} 0 obj\n".encode("ascii"))
        pdf.extend(objects[obj_id])
        pdf.extend(b"\nendobj\n")

    xref_offset = len(pdf)

    pdf.extend(f"xref\n0 {catalog_id + 1}\n".encode("ascii"))
    pdf.extend(b"0000000000 65535 f \n")

    for obj_id in range(1, catalog_id + 1):
        pdf.extend(f"{offsets[obj_id]:010d} 00000 n \n".encode("ascii"))

    pdf.extend(
        (
            f"trailer\n"
            f"<< /Size {catalog_id + 1} /Root {catalog_id} 0 R >>\n"
            f"startxref\n"
            f"{xref_offset}\n"
            f"%%EOF\n"
        ).encode("ascii")
    )

    out_path.write_bytes(pdf)

    depth = math.ceil(math.log(num_pages, fanout))
    return catalog_id, root_pages_id, depth


def main():
    if len(sys.argv) != 5:
        print(
            "Usage: python3 scripts/create_pdf_benchmark.py "
            "<output_dir> <pdf_count> <pages_per_pdf> <fanout>"
        )
        sys.exit(1)

    output_dir = Path(sys.argv[1])
    pdf_count = int(sys.argv[2])
    pages_per_pdf = int(sys.argv[3])
    fanout = int(sys.argv[4])

    output_dir.mkdir(parents=True, exist_ok=True)

    for i in range(1, pdf_count + 1):
        out_path = output_dir / f"complex_pagetree_{i:03d}_{pages_per_pdf}_pages.pdf"
        total_objects, root_pages_id, depth = create_pdf(
            out_path,
            pages_per_pdf,
            fanout,
        )

        print(
            f"Created {out_path} "
            f"pages={pages_per_pdf} "
            f"fanout={fanout} "
            f"depth={depth} "
            f"root_pages={root_pages_id} "
            f"objects={total_objects}"
        )


if __name__ == "__main__":
    main()