#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0A00
#endif
#ifndef UNICODE
#define UNICODE
#endif
#ifndef _UNICODE
#define _UNICODE
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif

#include <windows.h>
#include <compressapi.h>

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <string>
#include <vector>

namespace {

constexpr char kMagic[8] = {'X', 'Y', 'R', 'E', 'C', 'P', 'K', '1'};

std::string WideToUtf8(const std::wstring& s) {
  if (s.empty()) return "";
  int len = WideCharToMultiByte(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), nullptr, 0, nullptr, nullptr);
  std::string out(len, '\0');
  WideCharToMultiByte(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), &out[0], len, nullptr, nullptr);
  return out;
}

void AppendU32(std::vector<uint8_t>& buf, uint32_t v) {
  const uint8_t* p = reinterpret_cast<const uint8_t*>(&v);
  buf.insert(buf.end(), p, p + 4);
}

void AppendU64(std::vector<uint8_t>& buf, uint64_t v) {
  const uint8_t* p = reinterpret_cast<const uint8_t*>(&v);
  buf.insert(buf.end(), p, p + 8);
}

bool ReadWholeFile(const std::wstring& path, std::vector<uint8_t>& out) {
  HANDLE h = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                         OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (h == INVALID_HANDLE_VALUE) return false;
  LARGE_INTEGER sz{};
  bool ok = false;
  if (GetFileSizeEx(h, &sz) && sz.QuadPart >= 0) {
    out.resize(static_cast<size_t>(sz.QuadPart));
    size_t offset = 0;
    ok = true;
    while (offset < out.size()) {
      DWORD chunk = static_cast<DWORD>(std::min<size_t>(out.size() - offset, 1u << 24));
      DWORD read_bytes = 0;
      if (!ReadFile(h, out.data() + offset, chunk, &read_bytes, nullptr) || read_bytes == 0) {
        ok = false;
        break;
      }
      offset += read_bytes;
    }
  }
  CloseHandle(h);
  return ok;
}

void CollectFiles(
    const std::wstring& root,
    const std::wstring& rel,
    std::vector<std::pair<std::wstring, std::string>>& files) {
  std::wstring dir = rel.empty() ? root : (root + L"\\" + rel);
  WIN32_FIND_DATAW fd{};
  HANDLE h = FindFirstFileW((dir + L"\\*").c_str(), &fd);
  if (h == INVALID_HANDLE_VALUE) return;
  do {
    std::wstring name = fd.cFileName;
    if (name == L"." || name == L"..") continue;
    std::wstring sub_rel = rel.empty() ? name : (rel + L"\\" + name);
    std::wstring full = root + L"\\" + sub_rel;
    if (fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) {
      CollectFiles(root, sub_rel, files);
    } else {
      files.emplace_back(full, WideToUtf8(sub_rel));
    }
  } while (FindNextFileW(h, &fd));
  FindClose(h);
}

bool WriteAll(HANDLE h, const void* data, size_t size) {
  const uint8_t* p = reinterpret_cast<const uint8_t*>(data);
  size_t off = 0;
  while (off < size) {
    DWORD chunk = static_cast<DWORD>(std::min<size_t>(size - off, 1u << 24));
    DWORD written = 0;
    if (!WriteFile(h, p + off, chunk, &written, nullptr) || written == 0) return false;
    off += written;
  }
  return true;
}

}

int wmain(int argc, wchar_t** argv) {
  if (argc < 4) {
    fwprintf(stderr, L"Usage: packer.exe <stub_exe> <dist_dir> <out_setup_exe>\n");
    return 1;
  }

  std::wstring stub_path = argv[1];
  std::wstring dist_dir = argv[2];
  std::wstring out_path = argv[3];

  std::vector<uint8_t> stub_bytes;
  if (!ReadWholeFile(stub_path, stub_bytes)) {
    fwprintf(stderr, L"Failed to read stub: %ls\n", stub_path.c_str());
    return 2;
  }

  std::vector<std::pair<std::wstring, std::string>> files;
  CollectFiles(dist_dir, L"", files);
  if (files.empty()) {
    fwprintf(stderr, L"No files found in: %ls\n", dist_dir.c_str());
    return 3;
  }

  std::vector<uint8_t> raw_blob;
  AppendU32(raw_blob, static_cast<uint32_t>(files.size()));
  std::vector<uint8_t> file_buf;
  for (const auto& entry : files) {
    if (!ReadWholeFile(entry.first, file_buf)) {
      fwprintf(stderr, L"Failed to read file: %ls\n", entry.first.c_str());
      return 4;
    }
    AppendU32(raw_blob, static_cast<uint32_t>(entry.second.size()));
    raw_blob.insert(raw_blob.end(), entry.second.begin(), entry.second.end());
    AppendU64(raw_blob, static_cast<uint64_t>(file_buf.size()));
    raw_blob.insert(raw_blob.end(), file_buf.begin(), file_buf.end());
  }

  COMPRESSOR_HANDLE comp = nullptr;
  if (!CreateCompressor(COMPRESS_ALGORITHM_LZMS, nullptr, &comp)) {
    fwprintf(stderr, L"CreateCompressor failed (%lu)\n", GetLastError());
    return 5;
  }

  SIZE_T comp_cap = 0;
  Compress(comp, raw_blob.data(), raw_blob.size(), nullptr, 0, &comp_cap);
  std::vector<uint8_t> comp_blob(comp_cap);
  SIZE_T comp_size = 0;
  if (!Compress(comp, raw_blob.data(), raw_blob.size(),
                comp_blob.data(), comp_blob.size(), &comp_size)) {
    fwprintf(stderr, L"Compress failed (%lu)\n", GetLastError());
    CloseCompressor(comp);
    return 6;
  }
  CloseCompressor(comp);

  HANDLE out = CreateFileW(out_path.c_str(), GENERIC_WRITE, 0, nullptr,
                           CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (out == INVALID_HANDLE_VALUE) {
    fwprintf(stderr, L"Failed to create output: %ls (%lu)\n", out_path.c_str(), GetLastError());
    return 7;
  }

  uint64_t raw_u64 = raw_blob.size();
  uint64_t comp_u64 = comp_size;
  bool ok = WriteAll(out, stub_bytes.data(), stub_bytes.size()) &&
            WriteAll(out, comp_blob.data(), comp_size) &&
            WriteAll(out, &raw_u64, sizeof(raw_u64)) &&
            WriteAll(out, &comp_u64, sizeof(comp_u64)) &&
            WriteAll(out, kMagic, sizeof(kMagic));
  CloseHandle(out);
  if (!ok) {
    fwprintf(stderr, L"Write failed\n");
    return 8;
  }

  wprintf(L"Packed %zu files (%.2f MB -> %.2f MB) into %ls\n",
          files.size(),
          raw_blob.size() / (1024.0 * 1024.0),
          (stub_bytes.size() + comp_size) / (1024.0 * 1024.0),
          out_path.c_str());
  return 0;
}
